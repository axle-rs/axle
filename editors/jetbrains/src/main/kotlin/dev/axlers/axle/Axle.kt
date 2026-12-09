package dev.axlers.axle

import com.intellij.execution.ExecutionException
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.execution.process.CapturingProcessAdapter
import com.intellij.execution.process.OSProcessHandler
import com.intellij.execution.process.ProcessOutput
import java.nio.charset.StandardCharsets
import java.nio.file.Path
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

private const val POLL_MS = 100L

suspend fun capture(line: GeneralCommandLine): ProcessOutput =
    withContext(Dispatchers.IO) {
        val output = ProcessOutput()
        val handler = OSProcessHandler(line)
        handler.addProcessListener(CapturingProcessAdapter(output))
        handler.startNotify()
        try {
            while (!handler.waitFor(POLL_MS)) ensureActive()
        } catch (cancelled: CancellationException) {
            handler.destroyProcess()
            throw cancelled
        }
        output
    }

class Axle(val binary: Path, val root: Path) {
    private fun command(args: List<String>): GeneralCommandLine =
        GeneralCommandLine(listOf(binary.toString()) + args)
            .withWorkingDirectory(root)
            .withCharset(StandardCharsets.UTF_8)

    fun run(task: String, only: Boolean): GeneralCommandLine =
        command(listOf("run", task, "--summarize") + if (only) listOf("--only") else emptyList())
            .withEnvironment("CLICOLOR_FORCE", "1")

    fun lsp(): GeneralCommandLine = command(listOf("lsp"))

    fun daemon(): GeneralCommandLine = command(listOf("daemon")).withEnvironment("NO_COLOR", "1")

    suspend fun text(vararg args: String): String {
        val output =
            try {
                capture(command(args.toList()).withEnvironment("NO_COLOR", "1"))
            } catch (error: ExecutionException) {
                throw AxleException("Axle couldn't start: ${error.message}")
            }
        if (output.exitCode != 0 && output.stdout.isBlank()) {
            throw AxleException(
                "Axle couldn't run: ${output.stderr.trim().ifEmpty { "exit code ${output.exitCode}" }}"
            )
        }
        return output.stdout
    }

    suspend inline fun <reified T> json(vararg args: String): T = parse(text(*args))
}
