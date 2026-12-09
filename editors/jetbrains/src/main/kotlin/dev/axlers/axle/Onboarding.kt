package dev.axlers.axle

import com.intellij.execution.ExecutionException
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.ide.util.PropertiesComponent
import com.intellij.notification.NotificationAction
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.startup.ProjectActivity
import com.intellij.openapi.util.SystemInfo
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.platform.ide.progress.withBackgroundProgress
import java.nio.file.Path
import kotlinx.coroutines.launch

private const val DECLINED = "dev.axlers.axle.setUpDeclined"

private suspend fun execute(step: List<String>, root: Path, shell: Boolean) {
    val line = if (shell && SystemInfo.isWindows) listOf("cmd.exe", "/c") + step else step
    val output =
        try {
            capture(GeneralCommandLine(line).withWorkingDirectory(root))
        } catch (error: ExecutionException) {
            throw AxleException(
                "${step.joinToString(" ")} couldn't start, so Axle isn't set up yet: ${error.message}"
            )
        }
    if (output.exitCode != 0) {
        val reason = output.stderr.trim().lines().lastOrNull().orEmpty()
        throw AxleException(
            "${step.joinToString(" ")} failed, so Axle isn't set up yet. $reason".trim()
        )
    }
}

fun setUp(project: IdeProject) {
    val state = AxleState.getInstance(project)
    val root = state.root?.takeIf { state.trusted } ?: return
    state.scope.launch {
        try {
            withBackgroundProgress(project, "Setting up Axle") {
                val manifest =
                    manifest(root)
                        ?: throw AxleException(
                            "Axle needs a package.json at the root of the repository to set up."
                        )
                val binary = state.located()?.binary
                val (init, install) =
                    steps(packageManager(manifest, files(root)), binary?.toString())
                execute(init, root, binary == null)
                execute(install, root, true)
            }
            LocalFileSystem.getInstance().refreshNioFiles(listOf(root))
            state.refresh().join()
            inform(project, "Axle is set up. Its tasks are in the Axle tool window.")
        } catch (error: AxleException) {
            notify(project, error)
        }
    }
}

class AxleStartup : ProjectActivity {
    override suspend fun execute(project: IdeProject) {
        val state = AxleState.getInstance(project)
        state.refresh().join()
        val properties = PropertiesComponent.getInstance(project)
        if (state.trusted && state.needsSetup && !properties.getBoolean(DECLINED)) {
            inform(
                project,
                "This repository has a package.json but no Axle.",
                NotificationAction.createSimpleExpiring("Set Up Axle") { setUp(project) },
                NotificationAction.createSimpleExpiring("Don't Ask Again") {
                    properties.setValue(DECLINED, true)
                },
            )
        }
    }
}
