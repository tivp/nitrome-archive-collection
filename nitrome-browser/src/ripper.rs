use flate2::read::ZlibDecoder;
use image::{ImageFormat, RgbaImage};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use swf::{AudioCompression, BitmapFormat, SoundFormat, Tag};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_CACHED_GAMES: usize = 8;

static CACHE: OnceLock<Mutex<CacheState>> = OnceLock::new();

#[derive(Default)]
struct CacheState {
    order: Vec<String>,
    map: HashMap<String, Arc<ExtractedGame>>,
}

pub struct ExtractedSprite {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub orig_fmt: &'static str,
    pub orig_ext: &'static str,
    pub orig_mime: &'static str,
    pub orig_bytes: Vec<u8>,
    pub png_bytes: Vec<u8>,
}

pub struct ExtractedSound {
    pub id: u32,
    pub name: String,
    pub orig_fmt: &'static str,
    pub orig_ext: &'static str,
    pub orig_mime: &'static str,
    pub orig_bytes: Vec<u8>,
    pub playable_bytes: Vec<u8>,
    pub playable_mime: &'static str,
    pub playable_ext: &'static str,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
}

pub struct ExtractedGame {
    pub game: String,
    pub sprites: Vec<ExtractedSprite>,
    pub sounds: Vec<ExtractedSound>,
}

#[derive(Serialize)]
pub struct SpriteMeta {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub orig_fmt: &'static str,
    pub orig_ext: &'static str,
    pub orig_size: usize,
    pub png_size: usize,
}

#[derive(Serialize)]
pub struct SoundMeta {
    pub id: u32,
    pub name: String,
    pub orig_fmt: &'static str,
    pub orig_ext: &'static str,
    pub orig_size: usize,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub playable: bool,
}

#[derive(Serialize)]
pub struct GameAssetsMeta {
    pub game: String,
    pub sprites: Vec<SpriteMeta>,
    pub sounds: Vec<SoundMeta>,
}

impl ExtractedGame {
    pub fn to_meta(&self) -> GameAssetsMeta {
        GameAssetsMeta {
            game: self.game.clone(),
            sprites: self
                .sprites
                .iter()
                .map(|s| SpriteMeta {
                    id: s.id,
                    name: s.name.clone(),
                    width: s.width,
                    height: s.height,
                    orig_fmt: s.orig_fmt,
                    orig_ext: s.orig_ext,
                    orig_size: s.orig_bytes.len(),
                    png_size: s.png_bytes.len(),
                })
                .collect(),
            sounds: self
                .sounds
                .iter()
                .map(|s| SoundMeta {
                    id: s.id,
                    name: s.name.clone(),
                    orig_fmt: s.orig_fmt,
                    orig_ext: s.orig_ext,
                    orig_size: s.orig_bytes.len(),
                    duration_sec: s.duration_sec,
                    sample_rate: s.sample_rate,
                    channels: s.channels,
                    playable: !s.playable_bytes.is_empty(),
                })
                .collect(),
        }
    }
}

fn cache() -> &'static Mutex<CacheState> {
    CACHE.get_or_init(|| Mutex::new(CacheState::default()))
}

pub fn resolve_swf_in_root(site_root: &Path, game_rel: &str) -> Option<PathBuf> {
    let cleaned = game_rel.trim().trim_start_matches('/').replace('\\', "/");
    if cleaned.is_empty() || !cleaned.to_ascii_lowercase().ends_with(".swf") {
        return None;
    }
    let rel_no_prefix = cleaned.strip_prefix("swf/").unwrap_or(&cleaned);
    let mut path = site_root.join("swf");
    for comp in Path::new(rel_no_prefix).components() {
        match comp {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

fn sanitize_name(raw: &str, fallback: &str) -> String {
    // Take last segment after '.' for Flash package names like com.nitrome.HeroSprite
    let short = raw.rsplit('.').next().unwrap_or(raw).trim();
    let mut out = String::with_capacity(short.len());
    for ch in short.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch == ' ' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '-');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}

fn unique_name(used: &mut HashMap<String, usize>, base: &str) -> String {
    let key = base.to_ascii_lowercase();
    let count = used.entry(key).or_insert(0);
    *count += 1;
    if *count == 1 {
        base.to_string()
    } else {
        format!("{base}_{}", *count)
    }
}

pub fn extract_game(site_root: &Path, game_rel: &str) -> Result<Arc<ExtractedGame>, String> {
    let swf_path = resolve_swf_in_root(site_root, game_rel)
        .ok_or_else(|| format!("Juego SWF no encontrado: {game_rel}"))?;
    let key = game_rel
        .trim()
        .trim_start_matches('/')
        .replace('\\', "/")
        .strip_prefix("swf/")
        .unwrap_or(game_rel)
        .to_ascii_lowercase();

    {
        let guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.map.get(&key) {
            return Ok(Arc::clone(cached));
        }
    }

    let file = File::open(&swf_path).map_err(|e| format!("No se pudo abrir SWF: {e}"))?;
    let buf = swf::decompress_swf(file).map_err(|e| format!("Error al descomprimir SWF: {e}"))?;
    let parsed = swf::parse_swf(&buf).map_err(|e| format!("Error al analizar SWF: {e}"))?;

    // Extract sprites and sounds recursively (supports nested SWFs & media in DefineBinaryData).
    let mut ctx = ExtractCtx {
        sprites: Vec::new(),
        sounds: Vec::new(),
        used_sprite_names: HashMap::new(),
        used_sound_names: HashMap::new(),
        next_sprite_id: 1,
        next_sound_id: 1,
        stream_counter: 0,
    };
    extract_swf_tags(&parsed.tags, 0, &mut ctx);

    let mut sprites = ctx.sprites;
    let mut sounds = ctx.sounds;

    // Keep extraction order for sprites; sort sounds longest-first so music tracks appear at the top.
    sprites.sort_by(|a, b| a.id.cmp(&b.id));
    sounds.sort_by(|a, b| {
        b.duration_sec
            .partial_cmp(&a.duration_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });

    let extracted = Arc::new(ExtractedGame {
        game: game_rel.to_string(),
        sprites,
        sounds,
    });

    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.order.len() >= MAX_CACHED_GAMES {
        if let Some(oldest) = guard.order.first().cloned() {
            guard.order.remove(0);
            guard.map.remove(&oldest);
        }
    }
    guard.order.push(key.clone());
    guard.map.insert(key, Arc::clone(&extracted));

    Ok(extracted)
}

struct ExtractCtx {
    sprites: Vec<ExtractedSprite>,
    sounds: Vec<ExtractedSound>,
    used_sprite_names: HashMap<String, usize>,
    used_sound_names: HashMap<String, usize>,
    next_sprite_id: u32,
    next_sound_id: u32,
    stream_counter: usize,
}

impl ExtractCtx {
    fn alloc_sprite_id(&mut self) -> u32 {
        let id = self.next_sprite_id;
        self.next_sprite_id += 1;
        id
    }

    fn alloc_sound_id(&mut self) -> u32 {
        let id = self.next_sound_id;
        self.next_sound_id += 1;
        id
    }
}

fn extract_swf_tags(tags: &[Tag<'_>], depth: usize, ctx: &mut ExtractCtx) {
    // Pass 1: collect local names (SymbolClass / ExportAssets) and JpegTables for this SWF scope.
    let mut names: HashMap<u16, String> = HashMap::new();
    let mut jpeg_tables: Vec<u8> = Vec::new();
    collect_names_and_tables(tags, &mut names, &mut jpeg_tables);

    // Pass 2: extract sprites, sounds, streams, and embedded DefineBinaryData.
    let mut active_stream: Option<StreamAccumulator> = None;
    let mut streams: Vec<StreamAccumulator> = Vec::new();

    for tag in tags {
        match tag {
            Tag::DefineBits { id, jpeg_data } => {
                let merged = merge_jpeg_tables(&jpeg_tables, jpeg_data);
                let assigned = ctx.alloc_sprite_id();
                if let Some(sp) = build_image_sprite(
                    assigned,
                    *id,
                    &names,
                    &mut ctx.used_sprite_names,
                    merged,
                    None,
                    "sprite",
                ) {
                    ctx.sprites.push(sp);
                }
            }
            Tag::DefineBitsJpeg2 { id, jpeg_data } => {
                let cleaned = clean_swf_jpeg(jpeg_data);
                let assigned = ctx.alloc_sprite_id();
                if let Some(sp) = build_image_sprite(
                    assigned,
                    *id,
                    &names,
                    &mut ctx.used_sprite_names,
                    cleaned,
                    None,
                    "sprite",
                ) {
                    ctx.sprites.push(sp);
                }
            }
            Tag::DefineBitsJpeg3(jb) => {
                let cleaned = clean_swf_jpeg(jb.data);
                let alpha = if jb.alpha_data.is_empty() {
                    None
                } else {
                    zlib_decompress(jb.alpha_data).ok()
                };
                let assigned = ctx.alloc_sprite_id();
                if let Some(sp) = build_image_sprite(
                    assigned,
                    jb.id,
                    &names,
                    &mut ctx.used_sprite_names,
                    cleaned,
                    alpha.as_deref(),
                    "sprite",
                ) {
                    ctx.sprites.push(sp);
                }
            }
            Tag::DefineBitsLossless(ll) => {
                let assigned = ctx.alloc_sprite_id();
                if let Some(sp) =
                    build_lossless_sprite(assigned, ll, &names, &mut ctx.used_sprite_names)
                {
                    ctx.sprites.push(sp);
                }
            }
            Tag::DefineSound(sound) => {
                let assigned = ctx.alloc_sound_id();
                if let Some(snd) =
                    build_define_sound(assigned, sound, &names, &mut ctx.used_sound_names)
                {
                    ctx.sounds.push(snd);
                }
            }
            Tag::SoundStreamHead(head) | Tag::SoundStreamHead2(head) => {
                if let Some(acc) = active_stream.take() {
                    if !acc.data.is_empty() {
                        streams.push(acc);
                    }
                }
                if head.num_samples_per_block > 0 {
                    active_stream = Some(StreamAccumulator {
                        format: head.stream_format.clone(),
                        data: Vec::new(),
                        total_samples: 0,
                        fallback_samples_per_block: u32::from(head.num_samples_per_block),
                    });
                }
            }
            Tag::SoundStreamBlock(block) => {
                if let Some(acc) = active_stream.as_mut() {
                    acc.push_block(block);
                }
            }
            Tag::DefineSprite(sprite) => {
                let mut sp_stream: Option<StreamAccumulator> = None;
                for stag in &sprite.tags {
                    match stag {
                        Tag::SoundStreamHead(head) | Tag::SoundStreamHead2(head) => {
                            if let Some(acc) = sp_stream.take() {
                                if !acc.data.is_empty() {
                                    streams.push(acc);
                                }
                            }
                            if head.num_samples_per_block > 0 {
                                sp_stream = Some(StreamAccumulator {
                                    format: head.stream_format.clone(),
                                    data: Vec::new(),
                                    total_samples: 0,
                                    fallback_samples_per_block: u32::from(
                                        head.num_samples_per_block,
                                    ),
                                });
                            }
                        }
                        Tag::SoundStreamBlock(block) => {
                            if let Some(acc) = sp_stream.as_mut() {
                                acc.push_block(block);
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(acc) = sp_stream.take() {
                    if !acc.data.is_empty() {
                        streams.push(acc);
                    }
                }
            }
            Tag::DefineBinaryData(bd) => {
                let raw = bd.data;
                if raw.len() >= 8
                    && (raw.starts_with(b"CWS")
                        || raw.starts_with(b"FWS")
                        || raw.starts_with(b"ZWS"))
                {
                    if depth < 4 {
                        if let Ok(sub_buf) = swf::decompress_swf(Cursor::new(raw)) {
                            if let Ok(sub_parsed) = swf::parse_swf(&sub_buf) {
                                extract_swf_tags(&sub_parsed.tags, depth + 1, ctx);
                            }
                        }
                    }
                } else if raw.starts_with(b"\x89PNG\r\n\x1a\n")
                    || raw.starts_with(b"\xFF\xD8\xFF")
                    || raw.starts_with(b"GIF87a")
                    || raw.starts_with(b"GIF89a")
                {
                    let assigned = ctx.alloc_sprite_id();
                    if let Some(sp) = build_image_sprite(
                        assigned,
                        bd.id,
                        &names,
                        &mut ctx.used_sprite_names,
                        raw.to_vec(),
                        None,
                        "bin_sprite",
                    ) {
                        ctx.sprites.push(sp);
                    }
                } else {
                    let assigned = ctx.alloc_sound_id();
                    if let Some(snd) =
                        build_binary_audio(assigned, bd.id, raw, &names, &mut ctx.used_sound_names)
                    {
                        ctx.sounds.push(snd);
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(acc) = active_stream.take() {
        if !acc.data.is_empty() {
            streams.push(acc);
        }
    }

    for stream in streams {
        ctx.stream_counter += 1;
        let assigned = ctx.alloc_sound_id();
        if let Some(snd) =
            stream.into_sound(assigned, ctx.stream_counter, &mut ctx.used_sound_names)
        {
            ctx.sounds.push(snd);
        }
    }
}

fn collect_names_and_tables(
    tags: &[Tag<'_>],
    names: &mut HashMap<u16, String>,
    jpeg_tables: &mut Vec<u8>,
) {
    for tag in tags {
        match tag {
            Tag::JpegTables(tables) => {
                if !tables.is_empty() && jpeg_tables.is_empty() {
                    *jpeg_tables = tables.to_vec();
                }
            }
            Tag::ExportAssets(assets) => {
                for asset in assets {
                    let s = asset.name.to_string_lossy(swf::UTF_8);
                    names.entry(asset.id).or_insert(s);
                }
            }
            Tag::SymbolClass(links) => {
                for link in links {
                    if link.id != 0 {
                        let s = link.class_name.to_string_lossy(swf::UTF_8);
                        names.entry(link.id).or_insert(s);
                    }
                }
            }
            _ => {}
        }
    }
}

fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    let mut decoder = ZlibDecoder::new(data);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out)?;
    Ok(out)
}

fn strip_swf_jpeg_erroneous_prefix(data: &[u8]) -> &[u8] {
    if data.len() >= 4 && data[0] == 0xFF && data[1] == 0xD9 && data[2] == 0xFF && data[3] == 0xD8 {
        &data[4..]
    } else {
        data
    }
}

fn clean_swf_jpeg(data: &[u8]) -> Vec<u8> {
    let d = strip_swf_jpeg_erroneous_prefix(data);
    // Remove embedded FF D9 FF D8 boundary marker left by old Flash encoders
    if let Some(pos) = d.windows(4).position(|w| w == [0xFF, 0xD9, 0xFF, 0xD8]) {
        let mut out = Vec::with_capacity(d.len() - 4);
        out.extend_from_slice(&d[..pos]);
        out.extend_from_slice(&d[pos + 4..]);
        out
    } else {
        d.to_vec()
    }
}

fn merge_jpeg_tables(tables: &[u8], jpeg_data: &[u8]) -> Vec<u8> {
    let t = strip_swf_jpeg_erroneous_prefix(tables);
    let d = strip_swf_jpeg_erroneous_prefix(jpeg_data);
    if t.is_empty() {
        return clean_swf_jpeg(d);
    }
    let t_end = if t.len() >= 2 && t[t.len() - 2] == 0xFF && t[t.len() - 1] == 0xD9 {
        &t[..t.len() - 2]
    } else {
        t
    };
    let d_start = if d.len() >= 2 && d[0] == 0xFF && d[1] == 0xD8 {
        &d[2..]
    } else {
        d
    };
    let mut out = Vec::with_capacity(t_end.len() + d_start.len());
    out.extend_from_slice(t_end);
    out.extend_from_slice(d_start);
    out
}

fn encode_png(rgba: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

fn build_image_sprite(
    assigned_id: u32,
    char_id: u16,
    names: &HashMap<u16, String>,
    used_names: &mut HashMap<String, usize>,
    raw_bytes: Vec<u8>,
    alpha_data: Option<&[u8]>,
    prefix: &str,
) -> Option<ExtractedSprite> {
    if raw_bytes.len() < 4 {
        return None;
    }

    let (orig_fmt, orig_ext, orig_mime) = if raw_bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("PNG", "png", "image/png")
    } else if raw_bytes.starts_with(b"GIF8") {
        ("GIF", "gif", "image/gif")
    } else {
        ("JPG", "jpg", "image/jpeg")
    };

    let mut rgba = image::load_from_memory(&raw_bytes).ok()?.to_rgba8();
    if let Some(alpha) = alpha_data {
        let expected = (rgba.width() as usize) * (rgba.height() as usize);
        if alpha.len() >= expected {
            for (i, pixel) in rgba.pixels_mut().enumerate() {
                let a = alpha[i];
                if a == 0 {
                    pixel.0 = [0, 0, 0, 0];
                } else {
                    // Flash Jpeg3/4 stores alpha-premultiplied RGB values.
                    let af = f32::from(a);
                    let r = ((f32::from(pixel.0[0]) * 255.0) / af).min(255.0) as u8;
                    let g = ((f32::from(pixel.0[1]) * 255.0) / af).min(255.0) as u8;
                    let b = ((f32::from(pixel.0[2]) * 255.0) / af).min(255.0) as u8;
                    pixel.0 = [r, g, b, a];
                }
            }
        }
    }

    let png_bytes = if orig_fmt == "PNG" && alpha_data.is_none() {
        raw_bytes.clone()
    } else {
        encode_png(&rgba)?
    };

    let fallback = format!("{prefix}_{char_id}");
    let raw_name = names.get(&char_id).map(|s| s.as_str()).unwrap_or(&fallback);
    let safe = sanitize_name(raw_name, &fallback);
    let name = unique_name(used_names, &safe);

    Some(ExtractedSprite {
        id: assigned_id,
        name,
        width: rgba.width(),
        height: rgba.height(),
        orig_fmt,
        orig_ext,
        orig_mime,
        orig_bytes: raw_bytes,
        png_bytes,
    })
}

fn build_lossless_sprite(
    assigned_id: u32,
    ll: &swf::DefineBitsLossless<&[u8]>,
    names: &HashMap<u16, String>,
    used_names: &mut HashMap<String, usize>,
) -> Option<ExtractedSprite> {
    let w = u32::from(ll.width);
    let h = u32::from(ll.height);
    if w == 0 || h == 0 {
        return None;
    }

    let decomp = zlib_decompress(ll.data).ok()?;
    let mut rgba = RgbaImage::new(w, h);
    let is_v2 = ll.version == 2;

    match ll.format {
        BitmapFormat::ColorMap8 { num_colors } => {
            let pal_len = usize::from(num_colors) + 1;
            let entry_size = if is_v2 { 4 } else { 3 };
            let pal_bytes = pal_len * entry_size;
            if decomp.len() < pal_bytes {
                return None;
            }
            let mut palette = Vec::with_capacity(pal_len);
            for i in 0..pal_len {
                let off = i * entry_size;
                if is_v2 {
                    let (r, g, b, a) =
                        unpremultiply(decomp[off], decomp[off + 1], decomp[off + 2], decomp[off + 3]);
                    palette.push([r, g, b, a]);
                } else {
                    palette.push([decomp[off], decomp[off + 1], decomp[off + 2], 255]);
                }
            }
            let row_stride = (w as usize + 3) & !3;
            let pixels_data = &decomp[pal_bytes..];
            for y in 0..h {
                let row_off = y as usize * row_stride;
                for x in 0..w {
                    let idx_pos = row_off + x as usize;
                    if let Some(&color_idx) = pixels_data.get(idx_pos) {
                        if let Some(&px) = palette.get(usize::from(color_idx)) {
                            rgba.put_pixel(x, y, image::Rgba(px));
                        }
                    }
                }
            }
        }
        BitmapFormat::Rgb15 => {
            let row_bytes = (w as usize * 2 + 3) & !3;
            for y in 0..h {
                let row_off = y as usize * row_bytes;
                for x in 0..w {
                    let pos = row_off + x as usize * 2;
                    if pos + 1 >= decomp.len() {
                        break;
                    }
                    let val = u16::from_be_bytes([decomp[pos], decomp[pos + 1]]);
                    let r = (((val >> 10) & 0x1F) * 255 / 31) as u8;
                    let g = (((val >> 5) & 0x1F) * 255 / 31) as u8;
                    let b = ((val & 0x1F) * 255 / 31) as u8;
                    rgba.put_pixel(x, y, image::Rgba([r, g, b, 255]));
                }
            }
        }
        BitmapFormat::Rgb32 => {
            for y in 0..h {
                let row_off = y as usize * w as usize * 4;
                for x in 0..w {
                    let pos = row_off + x as usize * 4;
                    if pos + 3 >= decomp.len() {
                        break;
                    }
                    if is_v2 {
                        let a = decomp[pos];
                        let (r, g, b, a) =
                            unpremultiply(decomp[pos + 1], decomp[pos + 2], decomp[pos + 3], a);
                        rgba.put_pixel(x, y, image::Rgba([r, g, b, a]));
                    } else {
                        let r = decomp[pos + 1];
                        let g = decomp[pos + 2];
                        let b = decomp[pos + 3];
                        rgba.put_pixel(x, y, image::Rgba([r, g, b, 255]));
                    }
                }
            }
        }
    }

    let png_bytes = encode_png(&rgba)?;
    let char_id = ll.id;
    let fallback = format!("sprite_{char_id}");
    let raw_name = names
        .get(&char_id)
        .map(|s| s.as_str())
        .unwrap_or(&fallback);
    let safe = sanitize_name(raw_name, &fallback);
    let name = unique_name(used_names, &safe);

    Some(ExtractedSprite {
        id: assigned_id,
        name,
        width: w,
        height: h,
        orig_fmt: "PNG",
        orig_ext: "png",
        orig_mime: "image/png",
        orig_bytes: png_bytes.clone(),
        png_bytes,
    })
}

fn unpremultiply(r: u8, g: u8, b: u8, a: u8) -> (u8, u8, u8, u8) {
    if a == 0 {
        (0, 0, 0, 0)
    } else if a == 255 {
        (r, g, b, 255)
    } else {
        let af = f32::from(a);
        (
            ((f32::from(r) * 255.0) / af).min(255.0) as u8,
            ((f32::from(g) * 255.0) / af).min(255.0) as u8,
            ((f32::from(b) * 255.0) / af).min(255.0) as u8,
            a,
        )
    }
}

struct StreamAccumulator {
    format: SoundFormat,
    data: Vec<u8>,
    total_samples: u32,
    fallback_samples_per_block: u32,
}

impl StreamAccumulator {
    fn push_block(&mut self, block: &[u8]) {
        if self.format.compression == AudioCompression::Mp3 {
            if block.len() >= 4 {
                let sample_count = u32::from(u16::from_le_bytes([block[0], block[1]]));
                self.total_samples = self.total_samples.saturating_add(sample_count);
                self.data.extend_from_slice(&block[4..]);
            }
        } else {
            self.data.extend_from_slice(block);
            self.total_samples = self
                .total_samples
                .saturating_add(self.fallback_samples_per_block);
        }
    }

    fn into_sound(
        self,
        id: u32,
        index: usize,
        used_names: &mut HashMap<String, usize>,
    ) -> Option<ExtractedSound> {
        if self.data.is_empty() {
            return None;
        }
        let name = unique_name(used_names, &format!("stream_{index}"));
        build_sound_from_data(id, name, &self.format, self.total_samples, &self.data, true)
    }
}

fn build_define_sound(
    assigned_id: u32,
    sound: &swf::Sound<'_>,
    names: &HashMap<u16, String>,
    used_names: &mut HashMap<String, usize>,
) -> Option<ExtractedSound> {
    if sound.data.is_empty() {
        return None;
    }
    let char_id = sound.id;
    let fallback = format!("sound_{char_id}");
    let raw_name = names
        .get(&char_id)
        .map(|s| s.as_str())
        .unwrap_or(&fallback);
    let safe = sanitize_name(raw_name, &fallback);
    let name = unique_name(used_names, &safe);
    build_sound_from_data(
        assigned_id,
        name,
        &sound.format,
        sound.num_samples,
        sound.data,
        false,
    )
}

fn build_binary_audio(
    assigned_id: u32,
    char_id: u16,
    data: &[u8],
    names: &HashMap<u16, String>,
    used_names: &mut HashMap<String, usize>,
) -> Option<ExtractedSound> {
    if data.len() < 16 {
        return None;
    }

    let (orig_fmt, orig_ext, orig_mime, playable_mime, playable_ext, sample_rate, channels, dur) =
        if data.starts_with(b"OggS") {
            ("OGG", "ogg", "audio/ogg", "audio/ogg", "ogg", 44100, 2, 0.0)
        } else if data.len() >= 44 && data.starts_with(b"RIFF") && &data[8..12] == b"WAVE" {
            let (sr, ch, d) = parse_wav_header(data);
            ("WAV", "wav", "audio/wav", "audio/wav", "wav", sr, ch, d)
        } else if data.starts_with(b"fLaC") {
            ("FLAC", "flac", "audio/flac", "audio/flac", "flac", 44100, 2, 0.0)
        } else if data.starts_with(b"ID3")
            || (data.len() >= 128 && estimate_mp3_duration(data) >= 0.05)
        {
            let d = estimate_mp3_duration(data);
            ("MP3", "mp3", "audio/mpeg", "audio/mpeg", "mp3", 44100, 2, d)
        } else if data.starts_with(b"Extended Module:") {
            ("XM", "xm", "audio/xm", "", "", 0, 0, 0.0)
        } else if data.starts_with(b"IMPM") {
            ("IT", "it", "audio/x-it", "", "", 0, 0, 0.0)
        } else if data.len() >= 48 && &data[44..48] == b"SCRM" {
            ("S3M", "s3m", "audio/x-s3m", "", "", 0, 0, 0.0)
        } else if data.len() >= 1084
            && matches!(
                &data[1080..1084],
                b"M.K." | b"M!K!" | b"4CHN" | b"6CHN" | b"8CHN" | b"FLT4"
            )
        {
            ("MOD", "mod", "audio/x-mod", "", "", 0, 0, 0.0)
        } else if data.starts_with(b"MThd") {
            ("MID", "mid", "audio/midi", "", "", 0, 0, 0.0)
        } else {
            return None;
        };

    let fallback = format!("audio_{char_id}");
    let raw_name = names.get(&char_id).map(|s| s.as_str()).unwrap_or(&fallback);
    let safe = sanitize_name(raw_name, &fallback);
    let name = unique_name(used_names, &safe);

    let orig_bytes = data.to_vec();
    let playable_bytes = if playable_ext.is_empty() {
        Vec::new()
    } else {
        orig_bytes.clone()
    };

    Some(ExtractedSound {
        id: assigned_id,
        name,
        orig_fmt,
        orig_ext,
        orig_mime,
        orig_bytes,
        playable_bytes,
        playable_mime,
        playable_ext,
        duration_sec: dur,
        sample_rate,
        channels,
    })
}

fn parse_wav_header(data: &[u8]) -> (u32, u16, f64) {
    let mut sample_rate = 44100u32;
    let mut channels = 2u16;
    let mut byte_rate = 0u32;
    let mut data_len = 0u32;
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]);
        pos += 8;
        if id == b"fmt " && size >= 16 && pos + 16 <= data.len() {
            channels = u16::from_le_bytes([data[pos + 2], data[pos + 3]]).max(1);
            sample_rate = u32::from_le_bytes([
                data[pos + 4],
                data[pos + 5],
                data[pos + 6],
                data[pos + 7],
            ])
            .max(5512);
            byte_rate = u32::from_le_bytes([
                data[pos + 8],
                data[pos + 9],
                data[pos + 10],
                data[pos + 11],
            ]);
        } else if id == b"data" {
            data_len = size;
            break;
        }
        let step = (size as usize).saturating_add((size as usize) & 1);
        pos = pos.saturating_add(step);
    }
    let dur = if byte_rate > 0 && data_len > 0 {
        f64::from(data_len) / f64::from(byte_rate)
    } else {
        0.0
    };
    (sample_rate, channels, dur)
}

fn wrap_flv_audio(
    codec_id: u8,
    sample_rate: u32,
    is_16_bit: bool,
    is_stereo: bool,
    raw_data: &[u8],
) -> Vec<u8> {
    let sr_code: u8 = match sample_rate {
        0..=8000 => 0,      // 5.5 kHz
        8001..=16500 => 1,  // 11 kHz
        16501..=33000 => 2, // 22 kHz
        _ => 3,             // 44 kHz
    };
    let snd_hdr =
        ((codec_id & 0x0F) << 4) | (sr_code << 2) | (u8::from(is_16_bit) << 1) | u8::from(is_stereo);
    let payload_len = raw_data.len() + 1;
    let mut flv = Vec::with_capacity(13 + 11 + payload_len + 4);
    flv.extend_from_slice(b"FLV\x01\x04\x00\x00\x00\x09\x00\x00\x00\x00");
    flv.push(8); // Audio tag
    flv.push(((payload_len >> 16) & 0xFF) as u8);
    flv.push(((payload_len >> 8) & 0xFF) as u8);
    flv.push((payload_len & 0xFF) as u8);
    flv.extend_from_slice(&[0, 0, 0, 0]); // Timestamp
    flv.extend_from_slice(&[0, 0, 0]); // Stream ID
    flv.push(snd_hdr);
    flv.extend_from_slice(raw_data);
    let prev_tag_size = (11 + payload_len) as u32;
    flv.extend_from_slice(&prev_tag_size.to_be_bytes());
    flv
}

fn build_sound_from_data(
    id: u32,
    name: String,
    format: &SoundFormat,
    num_samples: u32,
    data: &[u8],
    is_stream: bool,
) -> Option<ExtractedSound> {
    let sample_rate = u32::from(format.sample_rate).max(5512);
    let channels: u16 = if format.is_stereo { 2 } else { 1 };
    let mut duration_sec = if num_samples > 0 {
        f64::from(num_samples) / f64::from(sample_rate)
    } else {
        0.0
    };

    match format.compression {
        AudioCompression::Mp3 => {
            let mp3_slice = if !is_stream && data.len() > 2 {
                // DefineSound MP3 starts with a 2-byte signed SeekSamples latency field.
                &data[2..]
            } else {
                data
            };
            if mp3_slice.is_empty() {
                return None;
            }
            if duration_sec <= 0.01 {
                duration_sec = estimate_mp3_duration(mp3_slice);
            }
            let bytes = mp3_slice.to_vec();
            Some(ExtractedSound {
                id,
                name,
                orig_fmt: "MP3",
                orig_ext: "mp3",
                orig_mime: "audio/mpeg",
                orig_bytes: bytes.clone(),
                playable_bytes: bytes,
                playable_mime: "audio/mpeg",
                playable_ext: "mp3",
                duration_sec,
                sample_rate,
                channels,
            })
        }
        AudioCompression::Uncompressed | AudioCompression::UncompressedUnknownEndian => {
            let bits: u16 = if format.is_16_bit { 16 } else { 8 };
            let wav = wrap_pcm_wav(data, sample_rate, channels, bits);
            if duration_sec <= 0.01 {
                let bytes_per_sample = usize::from(channels) * usize::from(bits / 8);
                if bytes_per_sample > 0 {
                    duration_sec = (data.len() / bytes_per_sample) as f64 / f64::from(sample_rate);
                }
            }
            Some(ExtractedSound {
                id,
                name,
                orig_fmt: "WAV",
                orig_ext: "wav",
                orig_mime: "audio/wav",
                orig_bytes: wav.clone(),
                playable_bytes: wav,
                playable_mime: "audio/wav",
                playable_ext: "wav",
                duration_sec,
                sample_rate,
                channels,
            })
        }
        AudioCompression::Adpcm => {
            let pcm_samples = decode_swf_adpcm(data, format.is_stereo);
            let mut pcm_bytes = Vec::with_capacity(pcm_samples.len() * 2);
            for s in &pcm_samples {
                pcm_bytes.extend_from_slice(&s.to_le_bytes());
            }
            let wav = wrap_pcm_wav(&pcm_bytes, sample_rate, channels, 16);
            if duration_sec <= 0.01 && !pcm_samples.is_empty() {
                duration_sec = (pcm_samples.len() / usize::from(channels)) as f64
                    / f64::from(sample_rate);
            }
            Some(ExtractedSound {
                id,
                name,
                orig_fmt: "ADPCM",
                orig_ext: "adpcm",
                orig_mime: "application/octet-stream",
                orig_bytes: data.to_vec(),
                playable_bytes: wav,
                playable_mime: "audio/wav",
                playable_ext: "wav",
                duration_sec,
                sample_rate,
                channels,
            })
        }
        AudioCompression::Nellymoser
        | AudioCompression::Nellymoser16Khz
        | AudioCompression::Nellymoser8Khz => {
            let (codec_id, eff_sr) = match format.compression {
                AudioCompression::Nellymoser16Khz => (4u8, 16000u32),
                AudioCompression::Nellymoser8Khz => (5u8, 8000u32),
                _ => (6u8, sample_rate),
            };
            let flv = wrap_flv_audio(codec_id, eff_sr, true, false, data);
            let playable = run_ffmpeg(&flv, "flv", "wav").unwrap_or_default();
            if duration_sec <= 0.01 && playable.len() > 44 {
                duration_sec = parse_wav_header(&playable).2;
            }
            let (playable_mime, playable_ext) = if playable.is_empty() {
                ("application/octet-stream", "nelly")
            } else {
                ("audio/wav", "wav")
            };
            Some(ExtractedSound {
                id,
                name,
                orig_fmt: "NELLY",
                orig_ext: "nelly",
                orig_mime: "application/octet-stream",
                orig_bytes: data.to_vec(),
                playable_bytes: playable,
                playable_mime,
                playable_ext,
                duration_sec,
                sample_rate: eff_sr,
                channels: 1,
            })
        }
        AudioCompression::Speex => {
            let flv = wrap_flv_audio(11u8, 16000u32, true, false, data);
            let playable = run_ffmpeg(&flv, "flv", "wav").unwrap_or_default();
            if duration_sec <= 0.01 && playable.len() > 44 {
                duration_sec = parse_wav_header(&playable).2;
            }
            let (playable_mime, playable_ext) = if playable.is_empty() {
                ("application/octet-stream", "spx")
            } else {
                ("audio/wav", "wav")
            };
            Some(ExtractedSound {
                id,
                name,
                orig_fmt: "SPEEX",
                orig_ext: "spx",
                orig_mime: "application/octet-stream",
                orig_bytes: data.to_vec(),
                playable_bytes: playable,
                playable_mime,
                playable_ext,
                duration_sec,
                sample_rate: 16000,
                channels: 1,
            })
        }
        _ => Some(ExtractedSound {
            id,
            name,
            orig_fmt: "RAW",
            orig_ext: "bin",
            orig_mime: "application/octet-stream",
            orig_bytes: data.to_vec(),
            playable_bytes: Vec::new(),
            playable_mime: "application/octet-stream",
            playable_ext: "bin",
            duration_sec,
            sample_rate,
            channels,
        }),
    }
}

fn wrap_pcm_wav(pcm_data: &[u8], sample_rate: u32, channels: u16, bits_per_sample: u16) -> Vec<u8> {
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits_per_sample / 8);
    let block_align = channels * (bits_per_sample / 8);
    let data_len = pcm_data.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);

    let mut out = Vec::with_capacity(44 + pcm_data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm_data);
    out
}

fn estimate_mp3_duration(data: &[u8]) -> f64 {
    // Simple MPEG1/2/2.5 Layer III frame header scan
    let mut pos = 0usize;
    let mut total_sec = 0.0f64;
    while pos + 4 <= data.len() {
        if data[pos] == 0xFF && (data[pos + 1] & 0xE0) == 0xE0 {
            let b1 = data[pos + 1];
            let b2 = data[pos + 2];
            let ver = (b1 >> 3) & 0x03; // 3=MPEG1, 2=MPEG2, 0=MPEG2.5
            let layer = (b1 >> 1) & 0x03; // 1=Layer III
            let br_idx = ((b2 >> 4) & 0x0F) as usize;
            let sr_idx = ((b2 >> 2) & 0x03) as usize;
            let pad = ((b2 >> 1) & 0x01) as usize;

            if layer == 1 && br_idx > 0 && br_idx < 15 && sr_idx < 3 {
                let bitrate_kbps = match ver {
                    3 => [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][br_idx],
                    _ => [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][br_idx],
                };
                let sample_rate = match ver {
                    3 => [44100, 48000, 32000][sr_idx],
                    2 => [22050, 24000, 16000][sr_idx],
                    0 => [11025, 12000, 8000][sr_idx],
                    _ => 0,
                };
                if sample_rate > 0 && bitrate_kbps > 0 {
                    let samples_per_frame = if ver == 3 { 1152 } else { 576 };
                    let frame_len = (samples_per_frame * bitrate_kbps * 125) / sample_rate + pad;
                    if frame_len >= 4 {
                        total_sec += samples_per_frame as f64 / sample_rate as f64;
                        pos += frame_len;
                        continue;
                    }
                }
            }
        }
        pos += 1;
    }
    total_sec
}

// Pure-Rust Flash SWF IMA-ADPCM decoder (2/3/4/5 bits/sample, mono & stereo).
const ADPCM_STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const ADPCM_INDEX_2: [i32; 2] = [-1, 2];
const ADPCM_INDEX_3: [i32; 4] = [-1, -1, 2, 4];
const ADPCM_INDEX_4: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
const ADPCM_INDEX_5: [i32; 16] = [
    -1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16,
];

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bits_left: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bits_left: 0,
        }
    }

    fn read_bits(&mut self, n: u8) -> Option<u32> {
        while self.bits_left < n {
            if self.byte_pos >= self.data.len() {
                return None;
            }
            self.bit_buf = (self.bit_buf << 8) | u32::from(self.data[self.byte_pos]);
            self.byte_pos += 1;
            self.bits_left += 8;
        }
        self.bits_left -= n;
        let mask = (1u32 << n) - 1;
        Some((self.bit_buf >> self.bits_left) & mask)
    }

    fn read_signed(&mut self, n: u8) -> Option<i32> {
        let v = self.read_bits(n)?;
        let sign_bit = 1u32 << (n - 1);
        if (v & sign_bit) != 0 {
            Some((v as i32) - (1i32 << n))
        } else {
            Some(v as i32)
        }
    }
}

fn decode_swf_adpcm(data: &[u8], is_stereo: bool) -> Vec<i16> {
    let mut reader = BitReader::new(data);
    let Some(code_size_bits) = reader.read_bits(2) else {
        return Vec::new();
    };
    let n_bits = (code_size_bits as u8) + 2; // 2..=5
    let index_table: &[i32] = match n_bits {
        2 => &ADPCM_INDEX_2,
        3 => &ADPCM_INDEX_3,
        4 => &ADPCM_INDEX_4,
        _ => &ADPCM_INDEX_5,
    };
    let channels = if is_stereo { 2usize } else { 1usize };
    let mut out = Vec::new();

    'outer: loop {
        let mut predictors = [0i32; 2];
        let mut step_indices = [0i32; 2];
        for ch in 0..channels {
            let Some(sample) = reader.read_signed(16) else {
                break 'outer;
            };
            let Some(idx) = reader.read_bits(6) else {
                break 'outer;
            };
            predictors[ch] = sample;
            step_indices[ch] = (idx as i32).clamp(0, 88);
            out.push(sample.clamp(-32768, 32767) as i16);
        }

        // Up to 4095 deltas per block
        for _ in 0..4095 {
            for ch in 0..channels {
                let Some(delta) = reader.read_bits(n_bits) else {
                    break 'outer;
                };
                let sign_mask = 1u32 << (n_bits - 1);
                let mag_mask = sign_mask - 1;
                let mag = (delta & mag_mask) as usize;
                let step = ADPCM_STEPS[step_indices[ch] as usize];
                let mut diff = step >> (n_bits - 1);
                for bit in 0..(n_bits - 1) {
                    if (delta & (1u32 << bit)) != 0 {
                        diff += step >> (n_bits - 2 - bit);
                    }
                }
                if (delta & sign_mask) != 0 {
                    predictors[ch] -= diff;
                } else {
                    predictors[ch] += diff;
                }
                predictors[ch] = predictors[ch].clamp(-32768, 32767);
                step_indices[ch] = (step_indices[ch] + index_table[mag]).clamp(0, 88);
                out.push(predictors[ch] as i16);
            }
        }
    }

    out
}

pub fn convert_audio(
    sound: &ExtractedSound,
    fmt: &str,
) -> Result<(Vec<u8>, &'static str, String), String> {
    match fmt {
        "original" => Ok((
            sound.orig_bytes.clone(),
            sound.orig_mime,
            format!("{}.{}", sound.name, sound.orig_ext),
        )),
        "play" => {
            if sound.playable_bytes.is_empty() {
                return Err("Este formato de audio no se puede reproducir directamente".to_string());
            }
            Ok((
                sound.playable_bytes.clone(),
                sound.playable_mime,
                format!("{}.{}", sound.name, sound.playable_ext),
            ))
        }
        "mp3" => {
            if sound.orig_mime == "audio/mpeg" {
                return Ok((
                    sound.orig_bytes.clone(),
                    "audio/mpeg",
                    format!("{}.mp3", sound.name),
                ));
            }
            if sound.playable_bytes.is_empty() {
                return Err("No hay datos de audio decodificables para convertir a MP3".to_string());
            }
            let mp3 = run_ffmpeg(&sound.playable_bytes, sound.playable_ext, "mp3")?;
            Ok((mp3, "audio/mpeg", format!("{}.mp3", sound.name)))
        }
        "wav" => {
            if sound.playable_mime == "audio/wav" {
                return Ok((
                    sound.playable_bytes.clone(),
                    "audio/wav",
                    format!("{}.wav", sound.name),
                ));
            }
            if sound.playable_bytes.is_empty() {
                return Err("No hay datos de audio decodificables para convertir a WAV".to_string());
            }
            let wav = run_ffmpeg(&sound.playable_bytes, sound.playable_ext, "wav")?;
            Ok((wav, "audio/wav", format!("{}.wav", sound.name)))
        }
        _ => Err("Formato de audio no soportado".to_string()),
    }
}

fn run_ffmpeg(input: &[u8], in_fmt: &str, out_fmt: &str) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", in_fmt, "-i", "pipe:0"]);
    if out_fmt == "mp3" {
        cmd.args(["-codec:a", "libmp3lame", "-q:a", "2", "-f", "mp3", "pipe:1"]);
    } else {
        cmd.args(["-f", "wav", "pipe:1"]);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar ffmpeg para convertir audio: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let input_vec = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input_vec);
        });
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Error esperando a ffmpeg: {e}"))?;

    if !output.status.success() || output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg falló al convertir a {out_fmt}: {err}"));
    }
    Ok(output.stdout)
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

// Pure-Rust ZIP builder (Store method 0, UTF-8 bit 0x0800) with zero extra crate dependencies.
fn build_store_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = data.len() as u32;
        let offset = out.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        out.extend_from_slice(&0u16.to_le_bytes()); // compression method = store (0)
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date (2022-01-01)
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        central.extend_from_slice(&0u16.to_le_bytes()); // store (0)
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);

    // End of central directory record
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    out
}

pub fn build_audio_zip(
    site_root: &Path,
    extracted: &ExtractedGame,
    min_sec: f64,
) -> Result<(Vec<u8>, String), String> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();

    for s in &extracted.sounds {
        if min_sec > 0.0 && s.duration_sec <= min_sec {
            continue;
        }
        let base_key = format!("{}.{}", s.name, s.orig_ext).to_ascii_lowercase();
        let cnt = used.entry(base_key).or_insert(0);
        *cnt += 1;
        let fname = if *cnt == 1 {
            format!("{}.{}", s.name, s.orig_ext)
        } else {
            format!("{}_{}.{}", s.name, *cnt, s.orig_ext)
        };
        entries.push((fname, s.orig_bytes.clone()));
    }

    if entries.is_empty() {
        return Err(if min_sec > 0.0 {
            format!("No hay pistas de audio con duración mayor a {min_sec:.0} segundos.")
        } else {
            "No hay archivos de audio para empaquetar en ZIP.".to_string()
        });
    }

    let stem = Path::new(&extracted.game)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("game");
    let cover_path = site_root.join("img").join("ico").join(format!("ico_{stem}.png"));
    if cover_path.is_file() {
        if let Ok(mut f) = File::open(&cover_path) {
            let mut cover_bytes = Vec::new();
            if f.read_to_end(&mut cover_bytes).is_ok() && !cover_bytes.is_empty() {
                entries.push(("cover.png".to_string(), cover_bytes));
            }
        }
    }

    let zip_name = if min_sec > 0.0 {
        format!("{stem}_ost.zip")
    } else {
        format!("{stem}_audio.zip")
    };
    Ok((build_store_zip(&entries), zip_name))
}

pub fn build_sprites_zip(
    extracted: &ExtractedGame,
    fmt: &str,
) -> Result<(Vec<u8>, String), String> {
    let as_png = fmt.eq_ignore_ascii_case("png");
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();

    for s in &extracted.sprites {
        let (ext, bytes) = if as_png {
            ("png", &s.png_bytes)
        } else {
            (s.orig_ext, &s.orig_bytes)
        };
        let base_key = format!("{}.{}", s.name, ext).to_ascii_lowercase();
        let cnt = used.entry(base_key).or_insert(0);
        *cnt += 1;
        let fname = if *cnt == 1 {
            format!("{}.{}", s.name, ext)
        } else {
            format!("{}_{}.{}", s.name, *cnt, ext)
        };
        entries.push((fname, bytes.clone()));
    }

    if entries.is_empty() {
        return Err("No hay sprites para empaquetar en ZIP.".to_string());
    }

    let stem = Path::new(&extracted.game)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("game");
    let zip_name = if as_png {
        format!("{stem}_sprites_png.zip")
    } else {
        format!("{stem}_sprites.zip")
    };
    Ok((build_store_zip(&entries), zip_name))
}
