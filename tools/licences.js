// Lists every crate that `cargo metadata` resolves for Windows, with its licence, and checks them
// against LICENSING.md. Writes reports/dependencies.md. Run: node tools/licences.js
const { execSync } = require('child_process');
const fs = require('fs'), path = require('path');
const root = path.join(__dirname, '..');
const run = c => execSync(c, { cwd: root, maxBuffer: 1 << 28 }).toString();
const meta = JSON.parse(run('.\\dev.cmd metadata --format-version 1 --offline --filter-platform x86_64-pc-windows-gnu'));
const allowed = new Set(['MIT', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC',
  'Zlib', 'Unicode-3.0', 'Unicode-DFS-2016', 'MPL-2.0', 'CC0-1.0', 'Unlicense', '0BSD', 'BSL-1.0', 'MIT-0']);
const noted = { 'LicenseRef-Slint-Royalty-free-2.0': 'Slint royalty-free, with the "About Slint" element' };
// An SPDX expression is fine if one alternative of every part is allowed.
function choose(text) {
  const tokens = text.replace(/\//g, ' OR ').replace(/ WITH /g, '~').match(/\(|\)|[^\s()]+/g); let i = 0;
  const atom = () => { if (tokens[i] === '(') { i++; const v = or(); i++; return v; }
    const t = tokens[i++].replace('~', ' WITH '); return allowed.has(t) || noted[t] ? t : null; };
  const and = () => { let v = atom(); while (tokens[i] === 'AND') { i++; const w = atom(); v = v && w ? `${v} and ${w}` : null; } return v; };
  const or = () => { const all = [and()]; while (tokens[i] === 'OR') { i++; all.push(and()); }
    return all.find(v => v && !noted[v]) || all.find(Boolean) || null; };
  return or();
}
const nodes = new Map(meta.resolve.nodes.map(n => [n.id, n])), packages = new Map(meta.packages.map(p => [p.id, p]));
// Everything that ends up in a program: normal dependencies only, without build and test helpers.
function closure(name, kinds) {
  const seen = new Set(), walk = id => { if (seen.has(id)) return; seen.add(id);
    for (const d of nodes.get(id).deps) if (d.dep_kinds.some(k => kinds.includes(k.kind))) walk(d.pkg); };
  walk(meta.packages.find(p => p.name === name && !p.source).id); return seen;
}
const inWindow = new Set([...closure('melofy-window', [null]), ...closure('melofy-desktop', [null])]), inPlay = closure('melofy-play', [null]), inEngine = closure('melofy-engine', [null]);
const inLab = closure('melofy-lab', [null, 'build']);
const rows = meta.packages.filter(p => p.source).map(p => ({ p, use: inEngine.has(p.id) ? 'engine' : inPlay.has(p.id) ? 'player'
  : inWindow.has(p.id) ? 'window' : inLab.has(p.id) ? 'lab only' : 'build or test', licence: p.license, pick: p.license ? choose(p.license) : null }));
rows.sort((a, b) => a.p.name.localeCompare(b.p.name) || a.p.version.localeCompare(b.p.version));
const bad = rows.filter(r => !r.pick), foreign = rows.filter(r => !r.p.source.startsWith('registry+'));
const count = {}; rows.forEach(r => { if (r.pick) count[r.pick] = (count[r.pick] || 0) + 1; });
const screen = [...inEngine].map(id => packages.get(id).name).filter(n => /slint|winit|femtovg|egui|iced|tao|wry|glutin|webview|gtk|qt/.test(n));
const out = [`# Dependencies and licences`, ``, `Made by \`node tools/licences.js\` from \`cargo metadata\` for Windows. ${rows.length} outside packages in all: ` +
  `${rows.filter(r => r.use === 'engine').length} in the engine, ${rows.filter(r => inPlay.has(r.p.id)).length} in the console player, ` +
  `${rows.filter(r => inWindow.has(r.p.id)).length} in the window program. The rest is used only to build or test.`, ``,
  `- Packages outside the allowed list: ${bad.length ? bad.map(r => `**${r.p.name} ${r.p.version}** (${r.licence}, ${r.use})`).join(', ') : 'none'}`,
  `- Packages that do not come from crates.io: ${foreign.length ? foreign.map(r => r.p.name).join(', ') : 'none'}`,
  `- Interface packages in the engine: ${screen.length ? screen.join(', ') : 'none'}`, ``,
  `## Font`, ``, `| Font | Version | Licence | Used in |`, `|---|---|---|---|`,
  `| Archivo Regular, Archivo Condensed SemiBold | 2.001 | SIL Open Font License 1.1, no reserved name ([text](../crates/melofy-ui/fonts/OFL.txt)) | window |`, ``,
  `Unchanged files of the Archivo project. Source and checksums: [DECISIONS.md](../docs/DECISIONS.md#font). The licence text is shipped as \`dist/licences/Archivo-OFL.txt\`.`, ``,
  `## Packages`, ``,
  `| Licence used | Packages |`, `|---|---|`, ...Object.entries(count).sort((a, b) => b[1] - a[1]).map(([k, v]) => `| ${noted[k] || k} | ${v} |`), ``,
  `| Package | Version | Stated licence | Used in |`, `|---|---|---|---|`,
  ...rows.map(r => `| ${r.p.name} | ${r.p.version} | ${r.licence || 'none stated'} | ${r.use} |`), ``];
fs.writeFileSync(path.join(root, 'reports', 'dependencies.md'), out.join('\n'));
console.log(out.slice(0, 26).join('\n'));
