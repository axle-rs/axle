process.stdin.once('data', () => {
    process.stderr.write('Traceback: something broke\n')
    process.exit(3)
})
