#!/usr/bin/env node
// Mutation check for a tagged `step` (hex-formal, model.md section 3).
//
// A line `// @m id` is dropped. `// @m id := replacement` is replaced by
// that text. `mutants.json` beside the file lists tags that change
// together: {"pairs": [["a", "b"]]}.
//
// From the package:
//   CHECK=verifyRulesHold node mutants.mjs src/domain/Order.hex
//   ONLY=onlyAdminShips CHECK=verifyRulesHold node mutants.mjs src/domain/Order.hex
//
// CHECK is part of the green verify... function's name, the one without
// ~expect. The script copies the package, runs `hex verify <Module> --json`
// on each mutant, and reads that document. A mutant is killed when that
// check's problems is not empty, or a witness the unmutated run reached
// is no longer reached. DEPTH and SYMMETRY are passed through.

import { spawn } from 'node:child_process'
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { cpus, tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'

const fileArg = process.argv[2]
const CHECK = process.env.CHECK || ''
const ONLY = process.env.ONLY || ''
const HEX = process.env.HEX || 'hex'

if (!fileArg || !CHECK) {
  console.error('usage: CHECK=<verify...> node mutants.mjs <file.hex>')
  process.exit(2)
}

const sourcePath = resolve(fileArg)
const sourceName = sourcePath.split('/').pop()
const stem = sourceName.replace(/\.hex$/, '')
const moduleName = stem[0].toUpperCase() + stem.slice(1)
let packageRoot = dirname(sourcePath)
while (!existsSync(join(packageRoot, 'hex.toml'))) {
  const parent = dirname(packageRoot)
  if (parent === packageRoot) {
    console.error('no hex.toml above ' + sourcePath)
    process.exit(2)
  }
  packageRoot = parent
}
const relativeSource = sourcePath.slice(packageRoot.length + 1)

const TAG = /^(\s*)(\S.*?)\s*\/\/ @m (\S+)(?: := (.*))?$/
const src = readFileSync(sourcePath, 'utf8').split('\n')
const sites = new Map()
src.forEach((line, i) => {
  const m = line.match(TAG)
  if (m) sites.set(m[3], { i, body: m[1] + (m[4] ?? '') })
})
if (sites.size === 0) {
  console.error('no // @m tags in ' + relativeSource)
  process.exit(2)
}

function mutate(ids) {
  const lines = src.slice()
  for (const id of ids) {
    const site = sites.get(id)
    if (!site) throw new Error('no @m tag ' + id)
    lines[site.i] = site.body
  }
  return { id: ids.join('+'), text: lines.join('\n') }
}

let pairs = []
const pairsPath = join(dirname(sourcePath), 'mutants.json')
if (existsSync(pairsPath)) {
  pairs = JSON.parse(readFileSync(pairsPath, 'utf8')).pairs || []
}
const mutants = [...[...sites.keys()].map(id => [id]), ...pairs]
  .map(mutate)
  .filter(mu => !ONLY || mu.id === ONLY)
if (mutants.length === 0) {
  console.error('ONLY=' + ONLY + ' matched no mutant')
  process.exit(2)
}

function absolutize(toml) {
  return toml.replace(/path\s*=\s*"([^"]+)"/g, (all, p) => {
    if (p.startsWith('/') || /^[A-Za-z]:/.test(p)) return all
    return `path = "${join(packageRoot, p)}"`
  })
}

function sh(cwd) {
  return new Promise(done => {
    const p = spawn(HEX, ['verify', moduleName, '--json'], { cwd, env: process.env })
    let out = ''
    let err = ''
    p.stdout.on('data', d => {
      out += d
    })
    p.stderr.on('data', d => {
      err += d
    })
    p.on('close', code => done({ code, out, err }))
  })
}

function readCheck(out, err) {
  let doc
  try {
    doc = JSON.parse(out)
  } catch {
    return { error: (err || out).split('\n').filter(Boolean).slice(0, 2).join(' | ') }
  }
  if (doc.version !== 1) return { error: 'JSON version is ' + doc.version + ', want 1' }
  const found = (doc.checks || []).filter(c => c.function && c.function.includes(CHECK))
  if (found.length !== 1) {
    const names = (doc.checks || []).map(c => c.function).join(', ') || '(none)'
    return { error: 'CHECK=' + CHECK + ' matched ' + found.length + ' of: ' + names }
  }
  const check = found[0]
  const problems = (check.problems || []).map(p => p.rule + ' (' + p.steps + ')')
  const reached = (check.witnesses || []).filter(w => w.reached).map(w => w.name)
  return { problems, reached, holds: check.holds === true }
}

async function check(text) {
  const dir = mkdtempSync(join(tmpdir(), 'hex-mutant-'))
  try {
    const toml = absolutize(readFileSync(join(packageRoot, 'hex.toml'), 'utf8'))
    writeFileSync(join(dir, 'hex.toml'), toml)
    cpSync(join(packageRoot, 'src'), join(dir, 'src'), { recursive: true })
    if (existsSync(join(packageRoot, 'migrations'))) {
      cpSync(join(packageRoot, 'migrations'), join(dir, 'migrations'), { recursive: true })
    }
    writeFileSync(join(dir, relativeSource), text)
    const { out, err } = await sh(dir)
    return readCheck(out, err)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

const baseText = src.join('\n')
const base = await check(baseText)
if (base.error || !base.holds || base.problems.length) {
  console.error('The unmutated model must hold every rule:', base)
  process.exit(1)
}
const baseReached = new Set(base.reached)

const queue = mutants.slice()
const workers = Math.max(1, Math.min(queue.length, Math.max(1, cpus().length - 2)))
await Promise.all(
  Array.from({ length: workers }, async () => {
    while (queue.length) {
      const mu = queue.shift()
      Object.assign(mu, await check(mu.text))
    }
  }),
)

const width = Math.max(...mutants.map(m => m.id.length))
for (const mu of mutants) {
  const lost = mu.error ? [] : [...baseReached].filter(name => !(mu.reached || []).includes(name))
  let status
  if (mu.error) status = 'ERROR ' + mu.error
  else if (mu.problems.length) status = 'killed: ' + mu.problems.join(', ')
  else if (lost.length) status = 'killed by witness: ' + lost.join(', ') + ' no longer reached'
  else if (!mu.holds) {
    mu.error = 'the check does not hold, and names no problem'
    status = 'ERROR ' + mu.error
  }
  else status = 'SURVIVES'
  mu.lost = lost
  console.log(mu.id.padEnd(width), status)
}
const live = mutants.filter(m => !m.error && !m.problems.length && !m.lost.length).length
const errors = mutants.filter(m => m.error).length
console.log(
  `\n${mutants.length - live - errors}/${mutants.length} mutants killed, ${live} survive` +
    (errors ? `, ${errors} did not build` : '') +
    ` (${moduleName}, ${CHECK}).`,
)
if (live > 0 || errors > 0) process.exit(1)
