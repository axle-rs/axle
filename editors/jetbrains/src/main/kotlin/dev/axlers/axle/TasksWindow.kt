package dev.axlers.axle

import com.intellij.icons.AllIcons
import com.intellij.ide.BrowserUtil
import com.intellij.openapi.Disposable
import com.intellij.openapi.actionSystem.ActionGroup
import com.intellij.openapi.actionSystem.ActionManager
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.actionSystem.DataKey
import com.intellij.openapi.actionSystem.DataSink
import com.intellij.openapi.actionSystem.UiDataProvider
import com.intellij.openapi.application.invokeLater
import com.intellij.openapi.options.ShowSettingsUtil
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.ui.SimpleToolWindowPanel
import com.intellij.openapi.wm.ToolWindow
import com.intellij.openapi.wm.ToolWindowFactory
import com.intellij.ui.ColoredTreeCellRenderer
import com.intellij.ui.PopupHandler
import com.intellij.ui.ScrollPaneFactory
import com.intellij.ui.SimpleTextAttributes
import com.intellij.ui.TreeSpeedSearch
import com.intellij.ui.content.ContentFactory
import com.intellij.ui.treeStructure.Tree
import com.intellij.util.EditSourceOnDoubleClickHandler
import com.intellij.util.EditSourceOnEnterKeyHandler
import com.intellij.util.ui.tree.TreeUtil
import javax.swing.JTree
import javax.swing.tree.DefaultMutableTreeNode
import javax.swing.tree.DefaultTreeModel

val TASK: DataKey<Defined> = DataKey.create("axle.task")
val PROJECT: DataKey<Project> = DataKey.create("axle.project")

const val TOOL_WINDOW = "Axle"
const val TASKS_TAB = "Tasks"

class AxleToolWindow : ToolWindowFactory, DumbAware {
    override fun createToolWindowContent(project: IdeProject, toolWindow: ToolWindow) {
        val panel = TasksPanel(project)
        val content = ContentFactory.getInstance().createContent(panel, TASKS_TAB, false)
        content.isCloseable = false
        content.setDisposer(panel)
        toolWindow.contentManager.addContent(content)
    }
}

private class Renderer(private val state: AxleState) : ColoredTreeCellRenderer() {
    override fun customizeCellRenderer(
        tree: JTree,
        value: Any?,
        selected: Boolean,
        expanded: Boolean,
        leaf: Boolean,
        row: Int,
        hasFocus: Boolean,
    ) {
        when (val found = (value as? DefaultMutableTreeNode)?.userObject) {
            is Project -> {
                icon = AllIcons.Nodes.Module
                append(found.name)
                if (found.path != ".")
                    append("  ${found.path}", SimpleTextAttributes.GRAYED_ATTRIBUTES)
            }
            is Defined -> {
                val rehearsed = state.rehearsal(found)
                val cache = cacheState(rehearsed)
                icon =
                    if (found.task.persistent) AllIcons.Webreferences.Server else cacheIcon(cache)
                append(found.task.name)
                val described = description(rehearsed, System.currentTimeMillis())
                if (described.isNotEmpty())
                    append("  $described", SimpleTextAttributes.GRAYED_ATTRIBUTES)
                toolTipText = tooltip(found.task, cache)
            }
        }
    }
}

class TasksPanel(private val project: IdeProject) :
    SimpleToolWindowPanel(true, true), UiDataProvider, Disposable {
    private val state = AxleState.getInstance(project)
    private val model = DefaultTreeModel(DefaultMutableTreeNode())
    val tree = Tree(model)
    private var expanded = false
    private var disposed = false

    init {
        tree.isRootVisible = false
        tree.showsRootHandles = true
        tree.cellRenderer = Renderer(state)
        TreeSpeedSearch.installOn(tree)
        EditSourceOnDoubleClickHandler.install(tree)
        EditSourceOnEnterKeyHandler.install(tree)
        val actions = ActionManager.getInstance()
        PopupHandler.installPopupMenu(tree, "Axle.TaskMenu", "AxleTasks")
        val toolbar =
            actions.createActionToolbar(
                "AxleTasks",
                actions.getAction("Axle.Toolbar") as ActionGroup,
                true,
            )
        toolbar.targetComponent = this
        setToolbar(toolbar.component)
        setContent(ScrollPaneFactory.createScrollPane(tree))
        project.messageBus
            .connect(this)
            .subscribe(AxleListener.TOPIC, AxleListener { invokeLater { update() } })
        update()
    }

    private fun selected(): Any? =
        (tree.selectionPath?.lastPathComponent as? DefaultMutableTreeNode)?.userObject

    override fun uiDataSnapshot(sink: DataSink) {
        val chosen = selected()
        val task = chosen as? Defined
        sink[TASK] = task
        sink[PROJECT] = task?.project ?: chosen as? Project
        if (task != null)
            sink.lazy(CommonDataKeys.NAVIGATABLE) { definition(project, task.task.definedAt) }
    }

    fun update() {
        if (disposed) return
        val open =
            TreeUtil.collectExpandedUserObjects(tree)
                .filterIsInstance<Project>()
                .map { it.name }
                .toSet()
        val root = DefaultMutableTreeNode()
        state.repository?.packages?.forEach { found ->
            val node = DefaultMutableTreeNode(found)
            found.tasks.forEach { node.add(DefaultMutableTreeNode(Defined(found, it), false)) }
            root.add(node)
        }
        model.setRoot(root)
        if (!expanded && root.childCount > 0) {
            TreeUtil.expandAll(tree)
            expanded = true
        } else {
            TreeUtil.treeNodeTraverser(root).filter(DefaultMutableTreeNode::class.java).forEach {
                node ->
                if ((node.userObject as? Project)?.name in open)
                    tree.expandPath(TreeUtil.getPathFromRoot(node))
            }
        }
        explain()
    }

    private fun explain() {
        val text = tree.emptyText
        text.clear()
        val problem = state.problem
        when {
            state.root == null -> text.text = "Open a folder to use Axle."
            !state.trusted ->
                text.text =
                    "Trust this project to use Axle: it runs the repository's binary and scripts."
            state.needsSetup ->
                text.setText("Axle isn't set up in this repository.").appendSecondaryText(
                    "Set Up Axle",
                    SimpleTextAttributes.LINK_PLAIN_ATTRIBUTES,
                ) {
                    setUp(project)
                }
            state.axle == null ->
                text.setText("Axle couldn't be found.").appendSecondaryText(
                    "Choose its binary",
                    SimpleTextAttributes.LINK_PLAIN_ATTRIBUTES,
                ) {
                    ShowSettingsUtil.getInstance()
                        .showSettingsDialog(project, AxleConfigurable::class.java)
                }
            problem != null -> {
                text.text = problem.message.orEmpty()
                problem.page?.let { page ->
                    text.appendSecondaryText(
                        "Read more",
                        SimpleTextAttributes.LINK_PLAIN_ATTRIBUTES,
                    ) {
                        BrowserUtil.browse(page)
                    }
                }
            }
            state.repository == null -> text.text = "Loading the tasks…"
            else -> text.text = "Axle found no tasks."
        }
    }

    override fun dispose() {
        disposed = true
    }
}
