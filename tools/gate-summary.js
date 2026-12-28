// Median and range of the runs that tools/gate.ps1 wrote. Run: node tools/gate-summary.js FOLDER
const fs = require('fs'), path = require('path'), folder = process.argv[2];
const runs = {};
for (const line of fs.readFileSync(path.join(folder, 'gate.csv'), 'utf8').replace(/\uFEFF/g, '').trim().split(/\r?\n/)) {
  const [name, , ...rest] = line.split(',');
  const values = {};
  for (const pair of rest.join(',').split(' ')) { const [k, v] = pair.split('='); if (v !== undefined) values[k] = +v; }
  (runs[name] ||= []).push(values);
}
const show = (label, list, digits = 1) => {
  const s = [...list].sort((a, b) => a - b);
  if (s.length) console.log(`${label}: n ${s.length}, median ${s[(s.length - 1) >> 1].toFixed(digits)}, range ${s[0].toFixed(digits)} to ${s[s.length - 1].toFixed(digits)}`);
};
const all = (name, key) => (runs[name] || []).map(v => v[key]);
show('start until first frame, ms', all('start', 'first_frame_ms'), 0);
for (const name of ['idle', 'playing', 'atmosphere', 'lyrics'])
  for (const [key, digits] of [['shown_ms', 0], ['private_mb', 1], ['ws_mb', 1], ['cpu_core_pct', 2], ['threads', 0], ['gpu_dedicated_mb', 1]])
    show(`${name} ${key}`, all(name, key), digits);
show('still, frames in 30 s', all('still', 'frames'), 0);
for (const key of ['median_ms', 'p99_ms', 'max_ms', 'over_16.7', 'frames', 'draw_p99_ms']) show(`scroll ${key}`, all('scroll', key), 2);
// Words: only frames while something is sung count. In the rests of 1.3 s between two lines the
// background alone is drawn, 15 times a second on purpose. The first rest in the log ends when the
// line at 35.22 s begins; from there the times in low-tide-radio.lrc say what is sung.
const sung = [[35.22, 40.87], [42.17, 47.83]];
const onTime = [], tail = [], worst = [];
for (const file of fs.readdirSync(folder).filter(f => /^words-\d+\.csv$/.test(f))) {
  const at = fs.readFileSync(path.join(folder, file), 'utf8').trim().split(/\r?\n/).slice(1).map(l => +l.split(',')[1] / 1000);
  let start = 0;
  for (let i = 1; i < at.length && at[i] < 3.2; i++) if (at[i] - at[i - 1] > 0.06) start = at[i];
  const gaps = [];
  for (let i = 1; i < at.length; i++) {
    const song = [at[i - 1], at[i]].map(v => v - start + 35.22);
    // A tenth of a second at both ends belongs to the change of lines.
    if (sung.some(([from, to]) => song[0] > from + 0.1 && song[1] < to - 0.1)) gaps.push((at[i] - at[i - 1]) * 1000);
  }
  gaps.sort((a, b) => a - b);
  // 17.7: a sixtieth of a second and 1 ms for the inexact clock of the log.
  onTime.push(100 * gaps.filter(g => g <= 17.7).length / gaps.length);
  tail.push(gaps[Math.floor(gaps.length * 0.99)]); worst.push(gaps[gaps.length - 1]);
}
show('words, frames on time in %', onTime, 2); show('words, 99 % of gaps within ms', tail); show('words, longest gap ms', worst);
console.log('words, each run:', onTime.map(v => v.toFixed(1)).join(' '), '|', tail.map(v => v.toFixed(1)).join(' '));
show('words draw_p99_ms', all('words', 'draw_p99_ms'), 2);
show('cycles, growth in MB', all('cycles', 'growth')); show('cycles, MB before', all('cycles', 'private_mb_before')); show('cycles, MB after', all('cycles', 'private_mb_after'));
