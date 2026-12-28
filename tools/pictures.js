// Takes a picture of every screen in both appearances, and compares it with the approved one.
//
//   node tools/pictures.js <preview.exe> <out folder> [--only name,name] [--approve] [--jobs 4]
//
// The program is the example `preview` of melofy-ui: a generated library and a clock instead of
// sound, so that a picture depends on nothing but the window. Approved pictures lie in
// tests/pictures. Fonts are drawn a little differently by each graphics card, so a picture counts as
// changed only if more than one pixel in two thousand differs clearly.
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');
const { read, write } = require('./png.js');

const args = process.argv.slice(2);
const option = (name) => { const at = args.indexOf(name); return at < 0 ? null : args.splice(at, 2)[1]; };
const flag = (name) => { const at = args.indexOf(name); if (at >= 0) args.splice(at, 1); return at >= 0; };
const only = option('--only')?.split(',');
const jobs = Number(option('--jobs') ?? 4);
const approve = flag('--approve');
const [exe, out] = args;
if (!exe || !out) { console.error('pictures.js <preview.exe> <out folder>'); process.exit(2); }
const approved = path.join(__dirname, '..', 'tests', 'pictures');

const both = ['albums', 'album-open', 'covers', 'covers-open', 'songs', 'chosen', 'artists', 'artist', 'playlists',
    'playlist', 'queue', 'menu', 'sort', 'settings', 'about', 'search', 'filtered', 'undo', 'scanning', 'away', 'names',
    'strip', 'empty'];
// The full Stage and the compact window are dark in both appearances.
const dark = ['lyrics', 'lyrics-line', 'lyrics-long', 'lyrics-scripts', 'lyrics-none', 'compact', 'large'];
const small = ['albums', 'covers', 'chosen', 'settings', 'search', 'names', 'playlist'];
const shots = [
    ...both.flatMap((s) => ['dark', 'light'].map((a) => [`${s}-${a}`, '--scene', s, '--appearance', a])),
    ...dark.map((s) => [`${s}-dark`, '--scene', s, '--appearance', 'dark']),
    ...small.map((s) => [`${s}-smallest`, '--scene', s, '--appearance', 'light', '--size', '480x560']),
    ...['settings', 'names', 'album-open'].map((s) => [`${s}-200`, '--scene', s, '--appearance', 'dark', '--scale', '2', '--size', '640x560']),
    // The component sheet and the designs of later versions.
    ...['colours', 'controls', 'rows', 'playlist', 'add-to-playlist', 'sound', 'servers', 'offline'].flatMap((page) =>
        ['dark', 'light'].map((a) => [`sheet-${page}-${a}`, '--sheet', page, '--appearance', a, '--size', page === 'rows' ? '1280x1150' : '1280x920'])),
].filter(([name]) => !only || only.some((o) => name === o || name.startsWith(`${o}-`)));

function take([name, ...rest], settle = 2000) {
    return new Promise((done) => {
        const file = path.join(out, `${name}.png`);
        fs.rmSync(file, { force: true });
        const child = spawn(exe, [...rest, '--paused', '--still', '--reduced-motion', 'on', '--snapshot', file, '--settle', String(settle)], { stdio: 'ignore' });
        const timer = setTimeout(() => child.kill(), 30000);
        child.on('exit', () => { clearTimeout(timer); done([name, fs.existsSync(file) ? check(name, file) : 'NO PICTURE']); });
        child.on('error', (e) => { clearTimeout(timer); done([name, e.message]); });
    });
}

function check(name, file) {
    const wanted = path.join(approved, `${name}.png`);
    if (approve) { fs.copyFileSync(file, wanted); return 'approved'; }
    if (!fs.existsSync(wanted)) return 'new';
    const [a, b] = [read(wanted), read(file)];
    if (a.width !== b.width || a.height !== b.height) return `CHANGED size ${b.width}x${b.height}`;
    let differ = 0;
    const marks = Buffer.from(b.rgba);
    for (let i = 0; i < a.rgba.length; i += 4) {
        const far = Math.max(Math.abs(a.rgba[i] - b.rgba[i]), Math.abs(a.rgba[i + 1] - b.rgba[i + 1]), Math.abs(a.rgba[i + 2] - b.rgba[i + 2]));
        if (far > 48) { differ++; marks[i] = 0; marks[i + 1] = 255; marks[i + 2] = 0; }
    }
    const pixels = a.width * a.height;
    if (differ * 2000 <= pixels) return 'same';
    fs.writeFileSync(path.join(out, `${name}.differs.png`), write(b.width, b.height, marks));
    return `CHANGED ${(differ * 100 / pixels).toFixed(2)} %`;
}

(async () => {
    fs.mkdirSync(out, { recursive: true });
    if (approve) fs.mkdirSync(approved, { recursive: true });
    const waiting = [...shots];
    const results = [];
    await Promise.all(Array.from({ length: jobs }, async () => {
        while (waiting.length) results.push(await take(waiting.shift()));
    }));
    // On a busy computer a cover may arrive after the picture. Whatever is not as approved gets a
    // second chance, alone and with more time.
    for (const result of results.filter(([, r]) => /^(CHANGED|NO)/.test(r))) {
        fs.rmSync(path.join(out, `${result[0]}.differs.png`), { force: true });
        [, result[1]] = await take(shots.find(([name]) => name === result[0]), 5000);
    }
    const bad = results.filter(([, r]) => /^(CHANGED|NO|.*E[A-Z]+)/.test(r));
    const count = (word) => results.filter(([, r]) => r === word).length;
    console.log(`${results.length} pictures: ${count('same')} same, ${count('new')} new, ${count('approved')} approved, ${bad.length} not as approved`);
    for (const [name, r] of bad) console.log(`  ${name}: ${r}`);
    process.exitCode = bad.length ? 1 : 0;
})();
