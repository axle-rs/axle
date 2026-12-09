package dev.axlers.axle

import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.platform.lsp.api.LspIntegrationProvider
import com.intellij.platform.lsp.api.ProjectWideLspClientDescriptor

private const val CONFIG = "axle.toml"

class AxleLanguageServer : LspIntegrationProvider {
    override fun fileOpened(
        project: IdeProject,
        file: VirtualFile,
        clientStarter: LspIntegrationProvider.LspClientStarter,
    ) {
        if (file.name != CONFIG) return
        val axle = AxleState.getInstance(project).axle ?: return
        clientStarter.ensureClientStarted(Descriptor(project, axle))
    }
}

private class Descriptor(project: IdeProject, private val axle: Axle) :
    ProjectWideLspClientDescriptor(project, "Axle") {
    override fun isSupportedFile(file: VirtualFile): Boolean = file.name == CONFIG

    override fun createCommandLine(): GeneralCommandLine = axle.lsp()
}
