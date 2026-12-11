import { spawn } from 'node:child_process'
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { argv, cwd, env } from 'node:process'
import { setTimeout as sleep } from 'node:timers/promises'

const [script, ...rest] = argv.slice(2)
const [action, value] = script.split(':')
const log = (text) =>
    appendFileSync(join(env.AXLE_ROOT, 'log.txt'), `${text} ${JSON.parse(env.AXLE_TASKS).join()}\n`)

if (action === 'stubborn' || action === 'asks') process.on('SIGINT', () => {})
if (action === 'graceful') {
    process.on('SIGINT', () => {
        log('interrupted')
        process.exit(0)
    })
}
if (action === 'slow-stop') {
    process.on('SIGINT', async () => {
        await sleep(Number(value))
        log('cleaned')
        process.exit(0)
    })
}
log('start')
if (action === 'wait') await sleep(Number(value))
if (action === 'slow-stop') {
    await sleep(Number(value) + 500)
    log('cleaned')
}
if (action === 'asks') console.log('Terminate batch job (Y/N)? ')
if (action === 'stubborn' || action === 'graceful' || action === 'asks') await sleep(60_000)
if (action === 'print') console.log(value)
if (action === 'flood') {
    await new Promise((done) => {
        process.stdout.write('\n'.repeat(Number(value)), done)
    })
}
if (action === 'env') console.log(env[value] ?? '')
if (action === 'paint') {
    console.log(`\u001B[1m${value}\u001B[22m: http://localhost:4200/`)
    await sleep(60_000)
}
if (action === 'serve') {
    console.log(value)
    await sleep(60_000)
}
if (action === 'warn') console.error(value)
if (action === 'args') console.log(JSON.stringify(rest))
if (action === 'where') console.log(cwd())
if (action === 'child') {
    const late = `setTimeout(() => require('fs').appendFileSync(${JSON.stringify(join(env.AXLE_ROOT, 'log.txt'))}, 'late\\n'), ${value})`
    spawn(process.execPath, ['-e', late], { stdio: 'inherit' })
    await sleep(60_000)
}
if (action === 'daemon') {
    spawn(process.execPath, ['-e', `setTimeout(() => {}, ${value})`], { stdio: 'inherit' }).unref()
}
if (action === 'flaky') {
    const counted = join(env.AXLE_ROOT, 'tries.txt')
    const tries = (existsSync(counted) ? Number(readFileSync(counted, 'utf8')) : 0) + 1
    writeFileSync(counted, String(tries))
    if (tries <= Number(value)) process.exit(1)
}
log('end')
process.exit(action === 'fail' ? Number(value) : 0)
