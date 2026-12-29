// The licence texts of everything inside melofy.exe and its installer, as those licences ask for.
// Run alone it prints them: node tools/notices.js
const { execFileSync } = require('child_process');
const fs = require('fs'), path = require('path');
const root = path.join(__dirname, '..');

function notices() {
    const run = ['/c', path.join(root, 'dev.cmd'), 'metadata', '--format-version', '1', '--offline', '--filter-platform', 'x86_64-pc-windows-gnu'];
    const meta = JSON.parse(execFileSync('cmd', run, { cwd: root, maxBuffer: 1 << 28 }));
    const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n])), packages = new Map(meta.packages.map((p) => [p.id, p]));
    const seen = new Set();
    const walk = (id) => {
        if (seen.has(id)) return;
        seen.add(id);
        for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) walk(d.pkg);
    };
    for (const name of ['melofy-desktop', 'melofy-setup']) walk(meta.packages.find((p) => p.name === name && !p.source).id);
    const all = [...seen].map((id) => packages.get(id)).filter((p) => p.source).sort((a, b) => a.name.localeCompare(b.name));
    // The same text often belongs to many packages; the lines with the names of the authors stay apart.
    const texts = new Map(), without = [];
    for (const p of all) {
        const folder = path.dirname(p.manifest_path);
        const found = fs.readdirSync(folder).filter((name) => /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(name) && fs.statSync(path.join(folder, name)).isFile());
        if (!found.length) without.push(p);
        for (const name of found) {
            const text = fs.readFileSync(path.join(folder, name), 'utf8').replace(/\r\n/g, '\n').trim();
            if (!texts.has(text)) texts.set(text, new Set());
            texts.get(text).add(`${p.name} ${p.version}`);
        }
    }
    const list = all.map((p) => `${p.name} ${p.version}  ${p.license ?? 'see its text'}  ${p.repository ?? `https://crates.io/crates/${p.name}`}`);
    const parts = [
        'Melofy contains these parts by others. Their source is at the addresses below and on https://crates.io.',
        list.join('\n'),
        ...[...texts].map(([text, names]) => `${'='.repeat(100)}\n${[...names].join(', ')}\n${'='.repeat(100)}\n\n${text}`),
    ];
    return parts.join('\n\n').replace(/\n/g, '\r\n');
}
module.exports = { notices };
if (require.main === module) process.stdout.write(notices());
