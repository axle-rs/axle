package dev.axlers.axle

import com.google.gson.GsonBuilder
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import com.intellij.ide.ui.LafManagerListener
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.application.EDT
import com.intellij.openapi.fileEditor.FileEditor
import com.intellij.openapi.fileEditor.FileEditorManager
import com.intellij.openapi.fileEditor.FileEditorPolicy
import com.intellij.openapi.fileEditor.FileEditorProvider
import com.intellij.openapi.fileEditor.FileEditorState
import com.intellij.openapi.fileEditor.OpenFileDescriptor
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.util.Disposer
import com.intellij.openapi.util.UserDataHolderBase
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.testFramework.LightVirtualFile
import com.intellij.ui.JBColor
import com.intellij.ui.jcef.JBCefApp
import com.intellij.ui.jcef.JBCefBrowser
import com.intellij.ui.jcef.JBCefBrowserBase
import com.intellij.ui.jcef.JBCefJSQuery
import java.beans.PropertyChangeListener
import java.nio.file.Path
import javax.swing.JComponent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface Request {
    data class Run(val id: Int, val dryRun: Boolean, val args: List<String>) : Request

    data class Open(val file: String) : Request

    data class Add(val id: Int, val plugin: String) : Request
}

private val PLUGIN = Regex("[a-z0-9][a-z0-9-]*")

private const val HOST = "<!-- HOST -->"
private val gson = GsonBuilder().serializeNulls().create()

fun request(text: String): Request? {
    val found =
        runCatching { JsonParser.parseString(text) }
            .getOrNull()
            ?.takeIf { it.isJsonObject }
            ?.asJsonObject ?: return null
    val kind = found.get("kind")?.takeIf { it.isJsonPrimitive }?.asString
    if (kind == "open")
        return found
            .get("file")
            ?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isString }
            ?.asString
            ?.let(Request::Open)
    val id =
        found.get("id")?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isNumber }?.asInt
            ?: return null
    if (kind == "add") {
        val plugin =
            found
                .get("plugin")
                ?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isString }
                ?.asString ?: return null
        return if (PLUGIN.matches(plugin)) Request.Add(id, plugin) else null
    }
    if (kind != "run") return null
    val dryRun =
        found
            .get("dryRun")
            ?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isBoolean }
            ?.asBoolean ?: return null
    val args = found.get("args")?.takeIf { it.isJsonArray }?.asJsonArray ?: return null
    if (!args.all { it.isJsonPrimitive && it.asJsonPrimitive.isString }) return null
    val listed = args.map { it.asString }
    if (listed.firstOrNull() != "generate") return null
    return Request.Run(id, dryRun, listed)
}

fun runArguments(run: Request.Run): List<String> =
    run.args + (if (run.dryRun) listOf("--dry-run") else emptyList()) + "--json"

fun inside(root: Path, file: String): Path? {
    val resolved = root.resolve(file).normalize()
    return resolved.takeIf {
        !Path.of(file).isAbsolute && it.startsWith(root.normalize()) && it != root.normalize()
    }
}

const val NEEDS_NEWER_AXLE =
    "The Generate form needs Axle 0.2.0 or later. Update @axle-rs/axle in this repository, then try again."

fun tooOld(message: String): Boolean = message.contains("'--html'")

fun theme(bright: Boolean): String = if (bright) "light" else "dark"

fun hosted(page: String, post: String, bright: Boolean): String =
    page.replace(
        HOST,
        """<script>
document.documentElement.dataset.theme = '${theme(bright)}'
window.axleHost = { post: (message) => { const json = JSON.stringify(message); $post } }
</script>""",
    )

fun added(id: Int, error: String?): String {
    val found = JsonObject()
    found.addProperty("kind", "added")
    found.addProperty("id", id)
    found.addProperty("ok", error == null)
    error?.let { found.addProperty("error", it) }
    return gson.toJson(found)
}

fun reply(id: Int, json: JsonObject?, error: String?, hint: String? = null): String {
    val found = JsonObject()
    found.addProperty("kind", "result")
    found.addProperty("id", id)
    found.addProperty("ok", json != null)
    json?.let { found.add("json", it) }
    error?.let { found.addProperty("error", it) }
    hint?.let { found.addProperty("hint", it) }
    return gson.toJson(found)
}

fun listed(text: String): String? {
    val generators = runCatching {
        JsonParser.parseString(text).asJsonObject.get("generators")
    }
        .getOrNull()
    if (generators == null || !generators.isJsonArray) return null
    val found = JsonObject()
    found.addProperty("kind", "generators")
    found.add("generators", generators)
    return gson.toJson(found)
}

class GenerateFile : LightVirtualFile("Axle: Generate") {
    init {
        isWritable = false
    }
}

class GenerateEditorProvider : FileEditorProvider, DumbAware {
    override fun accept(project: IdeProject, file: VirtualFile): Boolean = file is GenerateFile

    override fun acceptRequiresReadAction(): Boolean = false

    override fun createEditor(project: IdeProject, file: VirtualFile): FileEditor =
        GenerateEditor(project, file)

    override fun getEditorTypeId(): String = "axle-generate"

    override fun getPolicy(): FileEditorPolicy = FileEditorPolicy.HIDE_DEFAULT_EDITOR
}

class GenerateEditor(private val project: IdeProject, private val file: VirtualFile) :
    UserDataHolderBase(), FileEditor {
    private val browser = JBCefBrowser.createBuilder().setOffScreenRendering(false).build()
    private val query = JBCefJSQuery.create(browser as JBCefBrowserBase)

    init {
        Disposer.register(this, browser)
        Disposer.register(this, query)
        query.addHandler { text ->
            when (val asked = request(text)) {
                is Request.Run -> run(asked)
                is Request.Open -> open(asked.file)
                is Request.Add -> add(asked)
                null -> {}
            }
            null
        }
        ApplicationManager.getApplication()
            .messageBus
            .connect(this)
            .subscribe(
                LafManagerListener.TOPIC,
                LafManagerListener {
                    send("""{"kind":"theme","theme":"${theme(JBColor.isBright())}"}""")
                },
            )
        project.messageBus.connect(this).subscribe(AxleListener.TOPIC, AxleListener { reload() })
        load()
    }

    private fun reload() {
        val state = AxleState.getInstance(project)
        state.scope.launch {
            val message =
                try {
                    state.located()?.text("generate", "--json")?.let(::listed)
                } catch (_: AxleException) {
                    null
                } ?: return@launch
            withContext(Dispatchers.EDT) { send(message) }
        }
    }

    fun load() =
        ask(
            project,
            "Asking Axle for its generators",
            { axle ->
                try {
                    axle.text("generate", "--html")
                } catch (error: AxleException) {
                    throw if (tooOld(error.message.orEmpty())) AxleException(NEEDS_NEWER_AXLE)
                    else error
                }
            },
        ) { page ->
            browser.loadHTML(hosted(page, query.inject("json"), JBColor.isBright()))
        }

    private fun send(message: String) {
        browser.cefBrowser.executeJavaScript(
            "window.axleForm?.receive($message)",
            browser.cefBrowser.url,
            0,
        )
    }

    private fun run(run: Request.Run) {
        val state = AxleState.getInstance(project)
        state.scope.launch {
            val axle = state.located()
            val answer =
                try {
                    val text =
                        axle?.text(*runArguments(run).toTypedArray())
                            ?: throw AxleException("Axle isn't installed in this repository.")
                    reply(run.id, parse<JsonObject>(text), null)
                } catch (error: AxleException) {
                    reply(run.id, null, error.message, error.hint)
                }
            withContext(Dispatchers.EDT) { send(answer) }
            if (!run.dryRun) state.refresh()
        }
    }

    private fun add(add: Request.Add) {
        val state = AxleState.getInstance(project)
        state.scope.launch {
            val error =
                try {
                    (state.located()
                            ?: throw AxleException("Axle isn't installed in this repository."))
                        .text("add", add.plugin)
                    null
                } catch (error: AxleException) {
                    error.message ?: "Axle stopped without saying why."
                }
            withContext(Dispatchers.EDT) { send(added(add.id, error)) }
            if (error == null) state.refresh()
        }
    }

    private fun open(file: String) {
        val root = AxleState.getInstance(project).root ?: return
        val path = inside(root, file) ?: return
        ApplicationManager.getApplication().invokeLater {
            LocalFileSystem.getInstance().refreshAndFindFileByNioFile(path)?.let {
                OpenFileDescriptor(project, it).navigate(true)
            }
        }
    }

    override fun getComponent(): JComponent = browser.component

    override fun getPreferredFocusedComponent(): JComponent = browser.component

    override fun getName(): String = "Axle: Generate"

    override fun getFile(): VirtualFile = file

    override fun setState(state: FileEditorState) {}

    override fun isModified(): Boolean = false

    override fun isValid(): Boolean = true

    override fun addPropertyChangeListener(listener: PropertyChangeListener) {}

    override fun removePropertyChangeListener(listener: PropertyChangeListener) {}

    override fun dispose() {}
}

fun showGenerate(project: IdeProject) {
    if (!JBCefApp.isSupported()) {
        notify(
            project,
            AxleException(
                "The Generate form needs the IDE's built-in browser, which this IDE doesn't have. Run axle generate in a terminal instead."
            ),
        )
        return
    }
    val manager = FileEditorManager.getInstance(project)
    val open = manager.openFiles.firstOrNull { it is GenerateFile }
    if (open != null) {
        OpenFileDescriptor(project, open).navigate(true)
        manager.getEditors(open).filterIsInstance<GenerateEditor>().forEach { it.load() }
        return
    }
    OpenFileDescriptor(project, GenerateFile()).navigate(true)
}
