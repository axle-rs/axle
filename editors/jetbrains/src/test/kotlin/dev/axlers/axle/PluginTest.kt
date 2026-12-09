package dev.axlers.axle

import com.intellij.execution.RunManager
import com.intellij.execution.configurations.CommandLineState
import com.intellij.execution.configurations.RuntimeConfigurationError
import com.intellij.execution.executors.DefaultRunExecutor
import com.intellij.execution.process.KillableColoredProcessHandler
import com.intellij.execution.process.ProcessEvent
import com.intellij.execution.process.ProcessListener
import com.intellij.execution.runners.ExecutionEnvironmentBuilder
import com.intellij.openapi.actionSystem.ActionManager
import com.intellij.openapi.actionSystem.DefaultActionGroup
import com.intellij.openapi.util.Disposer
import com.intellij.openapi.util.Key
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.openapi.vfs.VfsUtil
import com.intellij.platform.lsp.api.LspClientDescriptor
import com.intellij.platform.lsp.api.LspIntegrationProvider
import com.intellij.platform.lsp.api.ProjectWideLspClientDescriptor
import com.intellij.psi.PsiManager
import com.intellij.psi.SyntaxTraverser
import com.intellij.testFramework.HeavyPlatformTestCase
import java.nio.file.Files
import java.nio.file.Path
import javax.swing.tree.DefaultMutableTreeNode
import kotlin.io.path.copyToRecursively
import kotlin.io.path.writeText
import kotlinx.coroutines.runBlocking
import org.jdom.Element

class PluginTest : HeavyPlatformTestCase() {
    private lateinit var root: Path

    @OptIn(kotlin.io.path.ExperimentalPathApi::class)
    override fun setUp() {
        super.setUp()
        root = Path.of(project.basePath!!)
        Path.of("../../tests/fixtures/tasks")
            .copyToRecursively(root, followLinks = false, overwrite = true)
        root.resolve("axle.toml").writeText("[cache]\ndir = \".axle/cache\"\n")
        VfsUtil.markDirtyAndRefresh(
            false,
            true,
            true,
            LocalFileSystem.getInstance().refreshAndFindFileByNioFile(root),
        )
        runBlocking { AxleState.getInstance(project).refresh().join() }
    }

    fun `test shows the plugin's version from the Tools menu`() {
        val actions = ActionManager.getInstance()
        val tools = actions.getAction("Axle.Tools") as DefaultActionGroup
        assertTrue(tools.childActionsOrStubs.any { actions.getId(it) == "Axle.ShowVersion" })
        assertTrue(pluginVersion(), pluginVersion().matches(Regex("""\d+\.\d+\.\d+.*""")))
    }

    fun `test reads the repository through the real axle`() {
        val state = AxleState.getInstance(project)
        assertNull(state.problem?.message, state.problem)
        assertEquals("npm", state.repository?.packageManager)
        assertFalse(state.needsSetup)
        val build = find(state.repository!!, "@fixture/web#build")!!
        assertTrue(cacheState(state.rehearsal(build)) != CacheState.UNKNOWN)
    }

    fun `test lists every package with its tasks in the tool window`() {
        val panel = TasksPanel(project)
        Disposer.register(testRootDisposable, panel)
        val nodes =
            (panel.tree.model.root as DefaultMutableTreeNode).children().toList().map {
                it as DefaultMutableTreeNode
            }
        assertContainsElements(
            nodes.map { (it.userObject as Project).name },
            "@fixture/core",
            "@fixture/web",
        )
        val web = nodes.single { (it.userObject as Project).name == "@fixture/web" }
        assertEquals(
            listOf("@fixture/web#build", "@fixture/web#test", "@fixture/web#broken"),
            web.children().toList().map {
                ((it as DefaultMutableTreeNode).userObject as Defined).name
            },
        )
    }

    fun `test puts a run icon beside each script Axle knows`() {
        val file =
            LocalFileSystem.getInstance()
                .refreshAndFindFileByNioFile(root.resolve("packages/web/package.json"))!!
        val json = PsiManager.getInstance(project).findFile(file)!!
        val marker = AxleRunLineMarker()
        val marked =
            SyntaxTraverser.psiTraverser(json).toList().filter {
                it.firstChild == null && marker.getInfo(it) != null
            }
        assertEquals(
            listOf("@fixture/web#build", "@fixture/web#test", "@fixture/web#broken"),
            marked.map { script(it)?.name },
        )
    }

    fun `test starts the language server and runs from the Axle it already found`() {
        val state = AxleState.getInstance(project)
        val found = state.axle!!
        AxleSettings.getInstance(project).path = "missing/axle"
        try {
            val file =
                LocalFileSystem.getInstance()
                    .refreshAndFindFileByNioFile(root.resolve("axle.toml"))!!
            val started = mutableListOf<LspClientDescriptor>()
            AxleLanguageServer()
                .fileOpened(
                    project,
                    file,
                    object : LspIntegrationProvider.LspClientStarter {
                        override fun ensureClientStarted(descriptor: LspClientDescriptor) {
                            started += descriptor
                        }
                    },
                )
            assertEquals(
                listOf(found.binary.toString()),
                started.map { (it as ProjectWideLspClientDescriptor).createCommandLine().exePath },
            )

            val factory = AxleRunConfigurationType.getInstance().configurationFactories.single()
            val settings = RunManager.getInstance(project).createConfiguration("build", factory)
            (settings.configuration as AxleRunConfiguration).task = "build"
            val environment =
                ExecutionEnvironmentBuilder.create(
                        DefaultRunExecutor.getRunExecutorInstance(),
                        settings,
                    )
                    .build()
            val run =
                settings.configuration.getState(environment.executor, environment)
                    as CommandLineState
            val result = run.execute(environment.executor, environment.runner)
            result.executionConsole?.let { Disposer.register(testRootDisposable, it) }
            val handler = result.processHandler as KillableColoredProcessHandler
            handler.startNotify()
            assertTrue(handler.waitFor(60_000))
            assertTrue(handler.commandLine, handler.commandLine.startsWith(found.binary.toString()))
        } finally {
            AxleSettings.getInstance(project).path = ""
        }
    }

    fun `test saves a run configuration and runs the task`() {
        val factory = AxleRunConfigurationType.getInstance().configurationFactories.single()
        val settings = RunManager.getInstance(project).createConfiguration("lint", factory)
        val configuration = settings.configuration as AxleRunConfiguration
        assertThrows(RuntimeConfigurationError::class.java) { configuration.checkConfiguration() }
        configuration.task = "//#lint"
        configuration.only = true
        val saved = Element("configuration")
        configuration.writeExternal(saved)
        val read = factory.createTemplateConfiguration(project) as AxleRunConfiguration
        read.readExternal(saved)
        assertEquals("//#lint" to true, read.task to read.only)

        val environment =
            ExecutionEnvironmentBuilder.create(
                    DefaultRunExecutor.getRunExecutorInstance(),
                    settings,
                )
                .build()
        val state = configuration.getState(environment.executor, environment) as CommandLineState
        val result = state.execute(environment.executor, environment.runner)
        result.executionConsole?.let { Disposer.register(testRootDisposable, it) }
        val handler = result.processHandler!!
        val output = StringBuilder()
        handler.addProcessListener(
            object : ProcessListener {
                override fun onTextAvailable(event: ProcessEvent, outputType: Key<*>) {
                    synchronized(output) { output.append(event.text) }
                }
            }
        )
        handler.startNotify()
        assertTrue(handler.waitFor(60_000))
        assertEquals(output.toString(), 0, handler.exitCode)
        assertTrue(output.toString(), "linted" in output)
        assertTrue(Files.isDirectory(root.resolve(".axle/runs")))
    }
}
