// Evaluates the runs of tools/compare.ps1 by the rule in reports/framework.md. Only undisturbed
// runs count. Run: node tools/compare-summary.js FOLDER [N]   (N: refreshes per picture, 3 at 180 Hz)
const fs = require('fs'), path = require('path'), folder = process.argv[2], N = +(process.argv[3] || 3);
const runs = {};
let disturbed = 0;
for (const line of fs.readFileSync(path.join(folder, 'compare.csv'), 'utf8').trim().split(/\r?\n/)) {
  const [build, kind, run, state, ...rest] = line.split(',');
  if (state !== 'ok') { disturbed++; continue; }
  const v = {};
  for (const pair of rest.join(',').split(' ')) { const [k, x] = pair.split('='); if (x !== undefined) v[k] = +x; }
  if (kind === 'words') {
    const rows = fs.readFileSync(path.join(folder, `${build}-words-${run}.csv`), 'utf8').trim().split(/\r?\n/).slice(1).map(l => l.split(','));
    const sung = [], change = [], draw = rows.map(r => +r[2]).sort((a, b) => a - b);
    for (let i = 1; i < rows.length; i++) {
      const [a, b] = [rows[i - 1], rows[i]], gap = { refreshes: b[3] - a[3], ms: b[1] - a[1] };
      if (a[5] === 'word' && b[5] === 'word') sung.push(gap);
      if (a[5] === 'change' && b[5] === 'change') change.push(gap);
    }
    const share = (list, fits) => list.length ? 100 * list.filter(fits).length / list.length : NaN;
    v['drawn_ms_99'] = draw[Math.min(draw.length - 1, Math.floor(draw.length * 0.99))];
    v['even_pct'] = share(sung, g => g.refreshes === N);
    v['change_not_late_pct'] = share(change, g => g.refreshes <= N);
    v['strict_16.7_pct'] = share(sung, g => g.ms <= 16.7);
    v['old_17.7_pct'] = share(sung, g => g.ms <= 17.7);
    v['sung_pictures'] = sung.length;
  }
  ((runs[kind] ||= {})[build] ||= []).push(v);
}
const wanted = { words: ['drawn_ms_99', 'even_pct', 'change_not_late_pct', 'strict_16.7_pct', 'old_17.7_pct', 'sung_pictures', 'others_pct'],
  lyrics: ['cpu_core_pct', 'private_mb', 'threads', 'others_pct'], playing: ['cpu_core_pct', 'private_mb', 'threads', 'others_pct'],
  idle: ['cpu_core_pct', 'private_mb', 'threads', 'others_pct'], still: ['frames', 'others_pct'] };
for (const [kind, builds] of Object.entries(runs)) for (const key of wanted[kind]) {
  const text = ['before', 'after'].map(build => {
    const s = (builds[build] || []).map(v => v[key]).sort((a, b) => a - b);
    return s.length ? `${build} ${s[(s.length - 1) >> 1].toFixed(2)} (${s[0].toFixed(2)} to ${s[s.length - 1].toFixed(2)}, n ${s.length})` : `${build} -`;
  });
  console.log(`${kind} ${key}: ${text.join('  |  ')}`);
}
console.log(`disturbed runs, repeated: ${disturbed}`);
