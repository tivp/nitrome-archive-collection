/* Authentic Nitrome.com pixel-art theme-reactive combobox generator.
 * Implements palette-indexed 9-slice frames, split-toggle arrow sprites,
 * checkmark sprite, and crisp 1px-outlined bitmap text labels via offscreen
 * <canvas> palette-swap so every skin renders 100% pixel-art geometry with
 * zero border-radius, zero blurry box-shadow, and zero CSS gradient hacks.
 */
(function (global) {
	'use strict';

	var DEFAULT_THEME = {
		barTop: '#59ACFF',
		barBottom: '#0671FF',
		barShine: '#9CD2FF',
		border: '#010C1C',
		titleOutline: '#0A2B66'
	};

	// Compact chunky 2x2-block stepped pixel-art checkmark (5x4 blocks -> 10x8 CSS px)
	var CHECK_ART = [
		'....#',
		'...##',
		'#.##.',
		'.##..'
	];

	// 10-row compact upright pixel-art bitmap glyphs (rows 0..1 ascender/accent, 2..7 x-height, 8..9 descender)
	var GLYPHS = {
		'e': ['.....','.....','.###.','#...#','#####','#....','#....','.####','.....','.....'],
		's': ['.....','.....','.####','#....','.###.','....#','....#','####.','.....','.....'],
		'p': ['.....','.....','####.','#...#','#...#','#...#','#...#','####.','#....','#....'],
		'a': ['.....','.....','.###.','....#','.####','#...#','#...#','.####','.....','.....'],
		'ñ': ['.###.','..#..','####.','#...#','#...#','#...#','#...#','#...#','.....','.....'],
		'o': ['.....','.....','.###.','#...#','#...#','#...#','#...#','.###.','.....','.....'],
		'l': ['##','.#','.#','.#','.#','.#','.#','##','..','..'],
		'n': ['.....','.....','####.','#...#','#...#','#...#','#...#','#...#','.....','.....'],
		'g': ['.....','.....','.####','#...#','#...#','#...#','#...#','.####','....#','.###.'],
		'i': ['.#','..','##','.#','.#','.#','.#','##','..','..'],
		'h': ['#....','#....','####.','#...#','#...#','#...#','#...#','#...#','.....','.....'],
		'р': ['.....','.....','####.','#...#','#...#','#...#','#...#','####.','#....','#....'],
		'у': ['.....','.....','#...#','#...#','#...#','#...#','#...#','.####','....#','.###.'],
		'с': ['.....','.....','.####','#....','#....','#....','#....','.####','.....','.....'],
		'к': ['.....','.....','#...#','#..#.','###..','#..#.','#...#','#...#','.....','.....'],
		'и': ['.....','.....','#...#','#..##','#.#.#','##..#','#...#','#...#','.....','.....'],
		'й': ['.###.','..#..','#...#','#..##','#.#.#','##..#','#...#','#...#','.....','.....']
	};

	var LANG_LABELS = {
		es: 'español',
		en: 'english',
		ru: 'русский'
	};

	var cache = {};
	var currentLabels = {};
	var currentLang = 'es';

	function hexToRgb(hex) {
		var h = String(hex || '#000000').replace('#', '');
		if (h.length === 3) {
			h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
		}
		return [
			parseInt(h.slice(0, 2), 16) || 0,
			parseInt(h.slice(2, 4), 16) || 0,
			parseInt(h.slice(4, 6), 16) || 0
		];
	}

	function clampByte(v) {
		return v < 0 ? 0 : (v > 255 ? 255 : Math.round(v));
	}

	function mix(c1, c2, t) {
		return [
			clampByte(c1[0] + (c2[0] - c1[0]) * t),
			clampByte(c1[1] + (c2[1] - c1[1]) * t),
			clampByte(c1[2] + (c2[2] - c1[2]) * t)
		];
	}

	function saturate(rgb, factor) {
		var avg = (rgb[0] + rgb[1] + rgb[2]) / 3;
		return [
			clampByte(avg + (rgb[0] - avg) * factor),
			clampByte(avg + (rgb[1] - avg) * factor),
			clampByte(avg + (rgb[2] - avg) * factor)
		];
	}

	function relLum(rgb) {
		var c = [0, 0, 0];
		for (var i = 0; i < 3; i++) {
			var v = rgb[i] / 255;
			c[i] = v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
		}
		return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
	}

	function ensureDark(rgb, maxLum) {
		var c = rgb.slice();
		for (var i = 0; i < 14; i++) {
			if (relLum(c) <= maxLum) return c;
			c = mix(c, [0, 0, 0], 0.22);
		}
		return c;
	}

	function derivePalette(meta) {
		var m = meta || DEFAULT_THEME;
		var barTop = hexToRgb(m.barTop || DEFAULT_THEME.barTop);
		var barBot = hexToRgb(m.barBottom || DEFAULT_THEME.barBottom);
		var barShine = m.barShine ? hexToRgb(m.barShine) : mix(barTop, [255, 255, 255], 0.55);
		var border = hexToRgb(m.border || DEFAULT_THEME.border);
		var outline = hexToRgb(m.titleOutline || m.border || DEFAULT_THEME.titleOutline);

		var darkHue = mix(outline, border, 0.25);
		var pillDark = mix(mix(barBot, [0, 0, 0], 0.45), outline, 0.30);
		var sbCore = [0, 0, 0];

		var activeFill = saturate(mix(barTop, barBot, 0.16), 1.15);
		var activeRim = m.activeRim === 'none'
			? activeFill
			: (m.activeRim ? hexToRgb(m.activeRim) : mix(barTop, [255, 255, 255], 0.80));
		var inactiveFill = saturate(mix(barBot, [0, 0, 0], 0.20), 1.08);
		var inactiveRim = m.inactiveRim === 'none'
			? inactiveFill
			: (m.inactiveRim ? hexToRgb(m.inactiveRim) : saturate(mix(barBot, barTop, 0.46), 1.10));

		return {
			outer: ensureDark(mix(darkHue, barBot, 0.20), 0.055),
			shine: mix(barShine, [255, 255, 255], 0.16),
			gloss: saturate(mix(barTop, barBot, 0.22), 1.08),
			body: barBot,
			bottomShine: saturate(mix(barTop, barBot, 0.12), 1.08),
			sideGloss: mix(barTop, barShine, 0.25),
			sideBody: mix(barBot, barTop, 0.52),
			panelHi: mix(barTop, [255, 255, 255], 0.30),
			panelSide: mix(barBot, barTop, 0.48),
			panelBody: saturate(mix(barBot, barTop, 0.16), 1.06),
			pillDark: pillDark,
			activeRim: activeRim,
			activeFill: activeFill,
			inactiveRim: inactiveRim,
			inactiveFill: inactiveFill,
			caret: ensureDark(mix(outline, barBot, 0.14), 0.060),
			textOutline: ensureDark(mix(outline, barBot, 0.10), 0.052),
			white: [255, 255, 255],
			// Search box roles matching exact Nitrome.com pixel scan
			sbCore: sbCore,
			sbInnerEdge: mix(sbCore, barBot, 0.14),
			sbRimTop: mix(barTop, barBot, 0.20),
			sbRimSide: mix(barTop, barBot, 0.32),
			sbRimBottom: mix(barShine, [255, 255, 255], 0.16),
			sbCornerMid: mix(barBot, barTop, 0.50),
			// 4-anchor barycentric roles for exact Nitrome.com circle-arrow button
			sbBtnF: barTop,
			sbBtnFHover: mix(barTop, barShine, 0.35),
			sbBtnB: barBot,
			sbBtnL: barShine,
			sbBtnLHover: mix(barShine, [255, 255, 255], 0.42),
			sbBtnK: ensureDark(mix(border, [0, 0, 0], 0.72), 0.012)
		};
	}

	function createCanvas(w, h) {
		var c = document.createElement('canvas');
		c.width = w;
		c.height = h;
		return c;
	}

	function setPx(data, w, x, y, rgb, a) {
		var idx = (y * w + x) * 4;
		data[idx] = rgb[0];
		data[idx + 1] = rgb[1];
		data[idx + 2] = rgb[2];
		data[idx + 3] = a === undefined ? 255 : a;
	}

	function buildToggleMain(p) {
		var w = 20, h = 22;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			for (var x = 0; x < w; x++) {
				// 1px stepped chamfer ONLY on left corners; right side stays open for shared seam
				if (x === 0 && (y === 0 || y === h - 1)) continue;
				if (y === 0 || y === h - 1 || x === 0) setPx(d, w, x, y, p.outer);
				else if (y === 1) setPx(d, w, x, y, p.shine);
				else if (y === h - 2) setPx(d, w, x, y, p.bottomShine);
				else if (x === 1) setPx(d, w, x, y, y <= 7 ? p.sideGloss : p.sideBody);
				else if (y <= 7) setPx(d, w, x, y, p.gloss);
				else setPx(d, w, x, y, p.body);
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildToggleArrow(p, direction) {
		var w = 20, h = 22;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			for (var x = 0; x < w; x++) {
				if (x === w - 1 && (y === 0 || y === h - 1)) continue;
				if (y === 0 || y === h - 1 || x === 0 || x === w - 1) setPx(d, w, x, y, p.outer);
				else if (x === 1) setPx(d, w, x, y, p.shine); // bright line next to shared dark seam
				else if (y === 1) setPx(d, w, x, y, p.shine);
				else if (y === h - 2) setPx(d, w, x, y, p.bottomShine);
				else if (x === w - 2) setPx(d, w, x, y, y <= 7 ? p.sideGloss : p.sideBody);
				else if (y <= 7) setPx(d, w, x, y, p.gloss);
				else setPx(d, w, x, y, p.body);
			}
		}
		// Chunky 2x2-block stepped pixel triangle (10x6 px) centered at x=5..14, y=8..13
		var rows = direction === 'down'
			? [[8, 5, 14], [10, 7, 12], [12, 9, 10]]
			: [[8, 9, 10], [10, 7, 12], [12, 5, 14]];
		for (var ri = 0; ri < rows.length; ri++) {
			var yStart = rows[ri][0];
			var xStart = rows[ri][1];
			var xEnd = rows[ri][2];
			for (var cy = yStart; cy < yStart + 2; cy++) {
				for (var cx = xStart; cx <= xEnd; cx++) {
					setPx(d, w, cx, cy, p.caret);
				}
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildMenuFrame(p) {
		var w = 18, h = 18;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			for (var x = 0; x < w; x++) {
				if ((x === 0 || x === w - 1) && (y === 0 || y === h - 1)) continue;
				if (y === 0 || y === h - 1 || x === 0 || x === w - 1) setPx(d, w, x, y, p.outer);
				else if (y === 1 || x === 1) setPx(d, w, x, y, p.panelHi);
				else if (y === h - 2 || x === w - 2) setPx(d, w, x, y, p.panelSide);
				else setPx(d, w, x, y, p.panelBody);
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildPill(p, active) {
		var w = 18, h = 18;
		var rim = active ? p.activeRim : p.inactiveRim;
		var fill = active ? p.activeFill : p.inactiveFill;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			for (var x = 0; x < w; x++) {
				if ((x === 0 || x === w - 1) && (y === 0 || y === h - 1)) continue;
				if (y === 0 || y === h - 1 || x === 0 || x === w - 1) setPx(d, w, x, y, p.pillDark);
				else if (y === 1 || y === h - 2 || x === 1 || x === w - 2) setPx(d, w, x, y, rim);
				else setPx(d, w, x, y, fill);
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildCheck(p) {
		// 5x4 blocks of 2x2 px -> 10x8 px chunky stepped pixel checkmark
		var w = 10, h = 8;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var by = 0; by < CHECK_ART.length; by++) {
			var row = CHECK_ART[by];
			for (var bx = 0; bx < row.length; bx++) {
				if (row[bx] !== '#') continue;
				for (var dy = 0; dy < 2; dy++) {
					for (var dx = 0; dx < 2; dx++) {
						setPx(d, w, bx * 2 + dx, by * 2 + dy, p.caret);
					}
				}
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildLabel(text, p) {
		var spacing = 1;
		var glyphs = [];
		var innerW = 0;
		for (var i = 0; i < text.length; i++) {
			var g = GLYPHS[text[i]];
			if (!g) continue;
			glyphs.push(g);
			innerW += g[0].length;
		}
		if (glyphs.length > 1) innerW += spacing * (glyphs.length - 1);
		var innerH = 10;
		var w = innerW + 2;
		var h = innerH + 2;
		var mask = new Uint8Array(w * h);

		var cx = 1;
		for (var gi = 0; gi < glyphs.length; gi++) {
			var glyph = glyphs[gi];
			var gw = glyph[0].length;
			for (var y = 0; y < glyph.length; y++) {
				var row = glyph[y];
				for (var x = 0; x < gw; x++) {
					if (row[x] === '#') {
						mask[(y + 1) * w + (cx + x)] = 1;
					}
				}
			}
			cx += gw + spacing;
		}

		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;

		// 8-neighbor solid 1px outline
		for (var py = 0; py < h; py++) {
			for (var px = 0; px < w; px++) {
				if (mask[py * w + px]) {
					setPx(d, w, px, py, p.white);
					continue;
				}
				var hit = false;
				for (var dy = -1; dy <= 1 && !hit; dy++) {
					for (var dx = -1; dx <= 1; dx++) {
						if (dy === 0 && dx === 0) continue;
						var ny = py + dy, nx = px + dx;
						if (ny >= 0 && ny < h && nx >= 0 && nx < w && mask[ny * w + nx]) {
							hit = true;
							break;
						}
					}
				}
				if (hit) setPx(d, w, px, py, p.textOutline);
			}
		}
		ctx.putImageData(img, 0, 0);
		return { src: c.toDataURL('image/png'), width: w, height: h };
	}

	function buildSearchFrame(p) {
		var w = 18, h = 26;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			for (var x = 0; x < w; x++) {
				// Stepped 2px pixel chamfer on all 4 corners matching exact ref2 scan
				if ((x <= 1 && y === 0) || (x === 0 && y === 1)) continue;
				if ((x >= w - 2 && y === 0) || (x === w - 1 && y === 1)) continue;
				if ((x <= 1 && y === h - 1) || (x === 0 && y === h - 2)) continue;
				if ((x >= w - 2 && y === h - 1) || (x === w - 1 && y === h - 2)) continue;

				if (y === 0) setPx(d, w, x, y, p.sbRimTop);
				else if (y === h - 1) setPx(d, w, x, y, p.sbRimBottom);
				else if (x === 0 || x === w - 1) setPx(d, w, x, y, p.sbRimSide);
				else if ((x === 1 && y === 1) || (x === w - 2 && y === 1)) setPx(d, w, x, y, p.sbCornerMid);
				else if ((x === 1 && y === h - 2) || (x === w - 2 && y === h - 2)) setPx(d, w, x, y, p.sbRimBottom);
				else if ((x === 2 && y === 1) || (x === w - 3 && y === 1)) setPx(d, w, x, y, p.sbInnerEdge);
				else if ((x === 2 && y === h - 2) || (x === w - 3 && y === h - 2)) setPx(d, w, x, y, p.sbInnerEdge);
				else if (x === 1 || x === w - 2) setPx(d, w, x, y, p.sbInnerEdge);
				else setPx(d, w, x, y, p.sbCore);
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	// Exact 15x15 barycentric weights [wF, wB, wL, wK] (0..100) decomposed from Nitrome.com's real circle-arrow button
	var SEARCH_BTN_WEIGHTS = [
		[0,0,0,0,0,0,0,[63,37,0,0],[68,32,0,0],0,0,0,0,0,0],
		[0,0,0,0,[0,18,0,82],[0,29,12,59],[0,21,5,74],[19,3,0,78],[22,76,0,2],[60,33,7,0],0,0,0,0,0],
		[0,0,[0,9,0,91],[15,41,0,44],[56,17,0,27],[75,23,2,0],[92,0,0,8],[61,28,0,11],[2,10,0,88],[17,1,0,82],[72,28,0,0],0,0,0,0],
		[0,[0,3,0,97],[11,60,0,29],[73,26,1,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[62,30,0,8],[0,8,11,81],[66,32,2,0],0,0,0],
		[0,[3,1,0,96],[77,23,0,0],[100,0,0,0],[100,0,0,0],[63,0,0,37],[26,0,0,74],[26,0,0,74],[87,0,0,13],[100,0,0,0],[55,21,0,24],[27,3,0,70],[56,43,1,0],[5,95,0,0],0],
		[0,[0,80,3,17],[100,0,0,0],[100,0,0,0],[67,0,1,32],[8,0,42,50],[0,0,82,18],[0,59,23,18],[84,13,0,3],[100,0,0,0],[80,4,0,16],[0,34,0,66],[41,46,0,13],[40,55,5,0],0],
		[0,[91,9,0,0],[100,0,0,0],[75,0,0,25],[0,2,38,60],[0,0,96,4],[0,0,100,0],[0,72,28,0],[82,17,1,0],[100,0,0,0],[100,0,0,0],[54,4,0,42],[40,0,0,60],[40,55,5,0],0],
		[0,[100,0,0,0],[100,0,0,0],[73,0,0,27],[0,0,38,62],[0,0,100,0],[0,0,100,0],[0,72,28,0],[82,17,1,0],[100,0,0,0],[100,0,0,0],[57,0,1,42],[40,0,0,60],[40,55,5,0],0],
		[0,[0,90,2,8],[100,0,0,0],[100,0,0,0],[58,38,4,0],[0,52,48,0],[8,5,87,0],[0,74,26,0],[82,17,1,0],[100,0,0,0],[94,6,0,0],[0,54,0,46],[40,0,0,60],[40,55,5,0],0],
		[0,[3,1,0,96],[77,18,5,0],[100,0,0,0],[100,0,0,0],[59,41,0,0],[17,83,0,0],[17,83,0,0],[86,14,0,0],[100,0,0,0],[68,15,0,17],[0,24,0,76],[40,39,0,21],[40,55,5,0],0],
		[0,[0,3,0,97],[12,66,0,22],[81,19,0,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[100,0,0,0],[61,31,8,0],[0,58,0,42],[23,7,0,70],[54,46,0,0],[10,89,1,0],0],
		[0,0,[0,10,0,90],[17,48,0,35],[65,13,0,22],[82,18,0,0],[100,0,0,0],[73,26,1,0],[65,6,0,29],[4,57,0,39],[16,4,0,80],[65,26,0,9],[8,92,0,0],0,0],
		[0,0,0,0,[0,22,0,78],[29,28,0,43],[56,0,0,44],[0,48,9,43],[0,2,0,98],[0,5,4,91],[80,18,0,2],0,0,0,0],
		[0,0,0,0,0,0,[0,14,0,86],[0,5,4,91],[9,88,0,3],[84,16,0,0],0,0,0,0,0],
		[0,0,0,0,0,0,0,[60,33,7,0],[81,19,0,0],0,0,0,0,0,0]
	];

	function buildSearchBtn(p, hover) {
		var w = 15, h = 15;
		var F = hover ? p.sbBtnFHover : p.sbBtnF;
		var B = p.sbBtnB;
		var L = hover ? p.sbBtnLHover : p.sbBtnL;
		var K = p.sbBtnK;
		var c = createCanvas(w, h);
		var ctx = c.getContext('2d');
		var img = ctx.createImageData(w, h);
		var d = img.data;
		for (var y = 0; y < h; y++) {
			var row = SEARCH_BTN_WEIGHTS[y];
			for (var x = 0; x < w; x++) {
				var wt = row[x];
				if (!wt) continue;
				var col = [
					clampByte((wt[0] * F[0] + wt[1] * B[0] + wt[2] * L[0] + wt[3] * K[0]) / 100),
					clampByte((wt[0] * F[1] + wt[1] * B[1] + wt[2] * L[1] + wt[3] * K[1]) / 100),
					clampByte((wt[0] * F[2] + wt[1] * B[2] + wt[2] * L[2] + wt[3] * K[2]) / 100)
				];
				setPx(d, w, x, y, col);
			}
		}
		ctx.putImageData(img, 0, 0);
		return c.toDataURL('image/png');
	}

	function buildAssets(meta) {
		var m = meta || DEFAULT_THEME;
		var key = [m.barTop, m.barBottom, m.barShine || '', m.border, m.titleOutline || ''].join('|');
		if (cache[key]) return cache[key];
		var p = derivePalette(m);
		var assets = {
			toggleMain: buildToggleMain(p),
			toggleArrowDown: buildToggleArrow(p, 'down'),
			toggleArrowUp: buildToggleArrow(p, 'up'),
			menuFrame: buildMenuFrame(p),
			optActive: buildPill(p, true),
			optInactive: buildPill(p, false),
			check: buildCheck(p),
			searchFrame: buildSearchFrame(p),
			searchBtn: buildSearchBtn(p, false),
			searchBtnHover: buildSearchBtn(p, true),
			textOutlineCss: 'rgb(' + p.textOutline.join(',') + ')',
			labels: {
				es: buildLabel(LANG_LABELS.es, p),
				en: buildLabel(LANG_LABELS.en, p),
				ru: buildLabel(LANG_LABELS.ru, p)
			}
		};
		cache[key] = assets;
		return assets;
	}

	function syncLabelImg(el, label) {
		if (!el || !label) return;
		el.src = label.src;
		el.width = label.width;
		el.height = label.height;
		el.style.width = label.width + 'px';
		el.style.height = label.height + 'px';
	}

	function applyTheme(meta) {
		var assets = buildAssets(meta);
		var root = document.documentElement.style;
		root.setProperty('--cb-toggle-main', 'url("' + assets.toggleMain + '")');
		root.setProperty('--cb-toggle-arrow-down', 'url("' + assets.toggleArrowDown + '")');
		root.setProperty('--cb-toggle-arrow-up', 'url("' + assets.toggleArrowUp + '")');
		root.setProperty('--cb-menu-frame', 'url("' + assets.menuFrame + '")');
		root.setProperty('--cb-opt-active', 'url("' + assets.optActive + '")');
		root.setProperty('--cb-opt-inactive', 'url("' + assets.optInactive + '")');
		root.setProperty('--cb-check', 'url("' + assets.check + '")');
		root.setProperty('--sb-frame', 'url("' + assets.searchFrame + '")');
		root.setProperty('--sb-btn', 'url("' + assets.searchBtn + '")');
		root.setProperty('--sb-btn-hover', 'url("' + assets.searchBtnHover + '")');
		root.setProperty('--cb-text-outline', assets.textOutlineCss);

		currentLabels = assets.labels;
		var optionImgs = document.querySelectorAll('.lang-label-img[data-label-lang]');
		for (var i = 0; i < optionImgs.length; i++) {
			var code = optionImgs[i].getAttribute('data-label-lang');
			syncLabelImg(optionImgs[i], currentLabels[code]);
		}
		syncLabelImg(document.getElementById('langCurrentLabelImg'), currentLabels[currentLang] || currentLabels.es);
	}

	function setLang(lang) {
		currentLang = LANG_LABELS[lang] ? lang : 'es';
		if (currentLabels[currentLang]) {
			syncLabelImg(document.getElementById('langCurrentLabelImg'), currentLabels[currentLang]);
		}
	}

	global.NitromeCombobox = {
		applyTheme: applyTheme,
		setLang: setLang
	};
})(window);
