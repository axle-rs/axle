package dev.axlers.axle

import com.intellij.icons.AllIcons
import com.intellij.ide.BrowserUtil
import com.intellij.ide.plugins.PluginManagerCore
import com.intellij.notification.NotificationAction
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.application.EDT
import com.intellij.openapi.extensions.PluginId
import com.intellij.openapi.fileEditor.OpenFileDescriptor
import com.intellij.openapi.fileTypes.PlainTextFileType
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.util.IconLoader
import com.intellij.openapi.util.io.FileUtil
import com.intellij.openapi.util.text.StringUtil
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.platform.ide.progress.withBackgroundProgress
import com.intellij.pom.Navigatable
import com.intellij.testFramework.LightVirtualFile
import javax.swing.Icon
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

object AxleIcons {
    @JvmField val Axle: Icon = IconLoader.getIcon("/icons/axle.svg", AxleIcons::class.java)
}

fun cacheIcon(state: CacheState): Icon =
    when (state) {
        CacheState.CACHED -> AllIcons.RunConfigurations.TestPassed
        CacheState.CHANGED -> AllIcons.RunConfigurations.TestNotRan
        CacheState.WAITING -> AllIcons.Vcs.History
        CacheState.UNCACHED -> AllIcons.Actions.Cancel
        CacheState.UNKNOWN -> AllIcons.Nodes.EmptyNode
    }

private const val GROUP = "Axle"

fun notify(project: IdeProject, error: AxleException) {
    val notification =
        NotificationGroupManager.getInstance()
            .getNotificationGroup(GROUP)
            .createNotification(
                StringUtil.escapeXmlEntities(error.message.orEmpty()),
                NotificationType.ERROR,
            )
    error.page?.let { page ->
        notification.addAction(
            NotificationAction.createSimple("Read more") { BrowserUtil.browse(page) }
        )
    }
    notification.notify(project)
}

fun inform(project: IdeProject, message: String, vararg actions: NotificationAction) {
    val notification =
        NotificationGroupManager.getInstance()
            .getNotificationGroup(GROUP)
            .createNotification(StringUtil.escapeXmlEntities(message), NotificationType.INFORMATION)
    actions.forEach(notification::addAction)
    notification.notify(project)
}

fun pluginVersion(): String =
    PluginManagerCore.getPlugin(PluginId.getId(PLUGIN_ID))?.version.orEmpty()

fun relative(root: java.nio.file.Path, file: VirtualFile): String? = runCatching {
    FileUtil.toSystemIndependentName(root.relativize(file.toNioPath()).toString())
}
    .getOrNull()

fun definition(project: IdeProject, location: Location?): Navigatable? {
    val root = AxleState.getInstance(project).root ?: return null
    val found =
        location?.let { LocalFileSystem.getInstance().findFileByNioFile(root.resolve(it.file)) }
            ?: return null
    return OpenFileDescriptor(project, found, maxOf(0, location.line - 1), 0)
}

fun <T> ask(
    project: IdeProject,
    title: String,
    question: suspend (Axle) -> T,
    answer: (T) -> Unit,
) {
    val state = AxleState.getInstance(project)
    state.scope.launch {
        val axle = state.located()
        if (axle == null) {
            notify(project, AxleException("Axle isn't installed in this repository."))
            return@launch
        }
        try {
            val found = withBackgroundProgress(project, title) { question(axle) }
            withContext(Dispatchers.EDT) { answer(found) }
        } catch (error: AxleException) {
            notify(project, error)
        }
    }
}

fun showText(project: IdeProject, title: String, vararg args: String) =
    ask(project, "Asking Axle", { it.text(*args) }) { text ->
        val file =
            LightVirtualFile(title, PlainTextFileType.INSTANCE, text).apply { isWritable = false }
        OpenFileDescriptor(project, file).navigate(true)
    }
