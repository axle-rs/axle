package dev.axlers.axle

import com.google.gson.Gson
import com.intellij.ide.trustedProjects.TrustedProjects
import com.intellij.ide.trustedProjects.TrustedProjectsListener
import com.intellij.openapi.Disposable
import com.intellij.openapi.application.EDT
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.vfs.newvfs.BulkFileListener
import com.intellij.openapi.vfs.newvfs.events.VFileEvent
import com.intellij.platform.lsp.api.LspClientManager
import com.intellij.util.messages.Topic
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val REFRESH_DELAY_MS = 500L
private const val REPORTS = "/.axle/runs/"

fun interface AxleListener {
    fun changed()

    companion object {
        @Topic.ProjectLevel
        val TOPIC: Topic<AxleListener> = Topic.create("Axle", AxleListener::class.java)
    }
}

fun files(folder: Path): List<String> = runCatching {
    Files.list(folder).use { it.map { file -> file.fileName.toString() }.toList() }
}
    .getOrDefault(emptyList())

fun manifest(folder: Path): Manifest? = runCatching {
    Gson().fromJson(Files.readString(folder.resolve("package.json")), Manifest::class.java)
}
    .getOrNull()

@Service(Service.Level.PROJECT)
class AxleState(private val project: IdeProject, val scope: CoroutineScope) : Disposable {
    val root: Path? = project.basePath?.let(Path::of)

    @Volatile
    var axle: Axle? = null
        private set

    @Volatile
    var repository: Repository? = null
        private set

    @Volatile
    var rehearsed: Map<String, Rehearsed> = emptyMap()
        private set

    @Volatile
    var problem: AxleException? = null
        private set

    @Volatile
    var needsSetup: Boolean = false
        private set

    private var loading: Job? = null

    @Volatile private var daemon: Daemon? = null

    @Volatile private var withoutDaemon: Path? = null

    fun rehearsal(defined: Defined): Rehearsed? = rehearsed[defined.name]

    val trusted: Boolean
        get() = TrustedProjects.isProjectTrusted(project)

    fun located(): Axle? {
        if (!trusted) return null
        val root = root ?: return null
        return locate(AxleSettings.getInstance(project).path, root, System.getenv())?.let {
            Axle(it, root)
        }
    }

    @Synchronized
    fun refresh(delayMs: Long = 0): Job {
        loading?.cancel()
        return scope
            .launch(Dispatchers.IO) {
                delay(delayMs)
                load()
            }
            .also { loading = it }
    }

    private fun publish() = project.messageBus.syncPublisher(AxleListener.TOPIC).changed()

    private suspend fun load() {
        val root = root ?: return
        val found = located()
        val restart = found?.binary != axle?.binary
        axle = found
        if (restart) {
            withContext(Dispatchers.EDT) {
                LspClientManager.getInstance(project)
                    .stopAndRestartClientsIfNeeded(AxleLanguageServer::class.java)
            }
        }
        needsSetup = needsSetup(manifest(root), files(root))
        if (found == null) {
            repository = null
            rehearsed = emptyMap()
            problem = null
            publish()
            return
        }
        try {
            val listed = answer<Repository>(found, "list", emptyMap(), "list", "--json")
            repository = listed
            problem = null
            publish()
            val names = taskNames(listed)
            rehearsed =
                if (names.isEmpty()) {
                    emptyMap()
                } else {
                    answer<Rehearsal>(
                            found,
                            "rehearse",
                            mapOf("tasks" to names),
                            "run",
                            *names.toTypedArray(),
                            "--dry=json",
                        )
                        .tasks
                        .associateBy { it.task }
                }
        } catch (error: AxleException) {
            problem = error
        }
        publish()
    }

    @Synchronized
    private fun daemonFor(found: Axle): Daemon? {
        daemon
            ?.takeIf { it.running && it.binary == found.binary }
            ?.let {
                return it
            }
        daemon?.close()
        daemon = null
        if (withoutDaemon == found.binary) return null
        return runCatching { Daemon(found) { refresh(REFRESH_DELAY_MS) } }
            .onFailure { withoutDaemon = found.binary }
            .getOrNull()
            .also { daemon = it }
    }

    private suspend inline fun <reified T> answer(
        found: Axle,
        method: String,
        params: Map<String, Any>,
        vararg args: String,
    ): T {
        daemonFor(found)?.let { running ->
            try {
                return running.ask(method, params, T::class.java)
            } catch (stopped: IOException) {
                withoutDaemon = found.binary
            }
        }
        return found.json<T>(*args)
    }

    override fun dispose() {
        daemon?.close()
    }

    companion object {
        fun getInstance(project: IdeProject): AxleState = project.service()
    }
}

fun watched(root: String, path: String): Boolean =
    path.startsWith("$root/") &&
        (path.endsWith("/package.json") ||
            path.endsWith("/axle.toml") ||
            (REPORTS in path && path.endsWith(".json")))

class AxleFiles(private val project: IdeProject) : BulkFileListener {
    override fun after(events: List<VFileEvent>) {
        val root = project.basePath ?: return
        if (events.any { watched(root, it.path) } && !project.isDisposed)
            AxleState.getInstance(project).refresh(REFRESH_DELAY_MS)
    }
}

class AxleTrust : TrustedProjectsListener {
    override fun onProjectTrusted(project: IdeProject) {
        if (!project.isDisposed) AxleState.getInstance(project).refresh()
    }
}
