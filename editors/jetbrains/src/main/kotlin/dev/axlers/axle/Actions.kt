package dev.axlers.axle

import com.intellij.icons.AllIcons
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.options.ShowSettingsUtil
import com.intellij.openapi.project.DumbAwareAction
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.ui.popup.JBPopupFactory

abstract class AxleAction : DumbAwareAction() {
    override fun getActionUpdateThread(): ActionUpdateThread = ActionUpdateThread.BGT
}

abstract class TaskAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        event.presentation.isEnabled = event.project != null && event.getData(TASK) != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        val task = event.getData(TASK) ?: return
        perform(project, task.name)
    }

    abstract fun perform(project: IdeProject, name: String)
}

class RefreshAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        event.presentation.isEnabled = event.project != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        event.project?.let { AxleState.getInstance(it).refresh() }
    }
}

class RunAction : TaskAction() {
    override fun perform(project: IdeProject, name: String) = runTask(project, name, false)
}

class RunOnlyAction : TaskAction() {
    override fun perform(project: IdeProject, name: String) = runTask(project, name, true)
}

class ExplainMissAction : TaskAction() {
    override fun perform(project: IdeProject, name: String) =
        showText(project, "why miss $name.txt", "why", "miss", name)
}

class ShowSettingsAction : AxleAction() {
    private fun chosen(event: AnActionEvent): Project? {
        event.getData(PROJECT)?.let {
            return it
        }
        val project = event.project ?: return null
        val state = AxleState.getInstance(project)
        val repository = state.repository ?: return null
        val file = event.getData(CommonDataKeys.VIRTUAL_FILE) ?: return null
        val root = state.root ?: return null
        return relative(root, file)?.let { owner(repository, it) }
    }

    override fun update(event: AnActionEvent) {
        event.presentation.isEnabled = event.project != null && chosen(event) != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        val found = chosen(event) ?: return
        showText(project, "${found.name} settings.txt", "show", found.name)
    }
}

class ShowGraphAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        val project = event.project
        event.presentation.isEnabled =
            project != null && AxleState.getInstance(project).repository != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        event.getData(TASK)?.let {
            return showGraph(project, it.name)
        }
        val names = AxleState.getInstance(project).repository?.let(::taskNames).orEmpty()
        JBPopupFactory.getInstance()
            .createPopupChooserBuilder(names)
            .setTitle("Show the Graph of")
            .setItemChosenCallback { showGraph(project, it) }
            .createPopup()
            .showCenteredInCurrentWindow(project)
    }
}

class GenerateAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        val project = event.project
        event.presentation.isEnabled =
            project != null && AxleState.getInstance(project).repository != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        event.project?.let(::showGenerate)
    }
}

class OpenSettingsAction : AxleAction() {
    override fun actionPerformed(event: AnActionEvent) {
        ShowSettingsUtil.getInstance()
            .showSettingsDialog(event.project, AxleConfigurable::class.java)
    }
}

class ShowVersionAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        event.presentation.isEnabled = event.project != null
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        inform(project, versionMessage(pluginVersion()))
    }
}

class SetUpAction : AxleAction() {
    override fun update(event: AnActionEvent) {
        val project = event.project
        event.presentation.isEnabledAndVisible =
            project != null && AxleState.getInstance(project).needsSetup
    }

    override fun actionPerformed(event: AnActionEvent) {
        event.project?.let(::setUp)
    }
}

class RunScriptAction(private val name: String, private val only: Boolean) :
    DumbAwareAction(
        if (only) "Run Task Without Dependencies" else "Run with Axle",
        null,
        if (only) AllIcons.Actions.Rerun else AllIcons.Actions.Execute,
    ) {
    override fun actionPerformed(event: AnActionEvent) {
        event.project?.let { runTask(it, name, only) }
    }
}
