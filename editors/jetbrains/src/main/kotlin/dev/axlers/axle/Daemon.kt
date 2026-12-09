package dev.axlers.axle

import com.google.gson.Gson
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import java.io.IOException
import java.nio.charset.StandardCharsets
import java.nio.file.Path
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.future.await

private val gson = Gson()

sealed interface Incoming {
    data class Answer(val id: Long, val result: String) : Incoming

    data class Refused(val id: Long, val error: AxleException) : Incoming

    data object Changed : Incoming
}

fun request(
    id: Long,
    method: String,
    params: Map<String, Any>,
): String =
    gson.toJson(mapOf("jsonrpc" to "2.0", "id" to id, "method" to method, "params" to params))

fun incoming(line: String): Incoming? {
    val message =
        runCatching { JsonParser.parseString(line) }
            .getOrNull()
            ?.takeIf { it.isJsonObject }
            ?.asJsonObject ?: return null
    if (message.get("method")?.takeIf { it.isJsonPrimitive }?.asString == "changed")
        return Incoming.Changed
    val id =
        message.get("id")?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isNumber }?.asLong
            ?: return null
    val error = message.get("error")?.takeIf { it.isJsonObject }?.asJsonObject
    return if (error != null) Incoming.Refused(id, refused(error))
    else Incoming.Answer(id, message.get("result")?.toString() ?: "null")
}

private fun refused(error: JsonObject): AxleException {
    val text = error.get("message")?.takeIf { it.isJsonPrimitive }?.asString
    val code =
        error
            .get("data")
            ?.takeIf { it.isJsonObject }
            ?.asJsonObject
            ?.get("code")
            ?.takeIf { it.isJsonPrimitive }
            ?.asString
    return AxleException(text ?: "Axle failed without a message", code?.let { "$PAGES$it/" })
}

class Daemon(
    axle: Axle,
    private val changed: () -> Unit,
) : AutoCloseable {
    val binary: Path = axle.binary
    private val process: Process =
        axle.daemon().toProcessBuilder().redirectError(ProcessBuilder.Redirect.DISCARD).start()
    private val input = process.outputStream.bufferedWriter(StandardCharsets.UTF_8)
    private val waiting = ConcurrentHashMap<Long, CompletableFuture<String>>()
    private val next = AtomicLong(1)

    @Volatile private var ended: IOException? = null

    init {
        Thread.ofPlatform().daemon().name("Axle daemon").start {
            try {
                process.inputStream.bufferedReader(StandardCharsets.UTF_8).useLines { lines ->
                    lines.forEach { line -> received(incoming(line)) }
                }
            } catch (_: IOException) {}
            end("it stopped")
        }
    }

    val running: Boolean
        get() = ended == null && process.isAlive

    private fun received(message: Incoming?) {
        when (message) {
            Incoming.Changed -> changed()
            is Incoming.Answer -> waiting.remove(message.id)?.complete(message.result)
            is Incoming.Refused -> waiting.remove(message.id)?.completeExceptionally(message.error)
            null -> {}
        }
    }

    suspend fun <T> ask(
        method: String,
        params: Map<String, Any>,
        type: Class<T>,
    ): T {
        ended?.let { throw it }
        val id = next.getAndIncrement()
        val answer = CompletableFuture<String>()
        waiting[id] = answer
        try {
            synchronized(input) {
                input.write(request(id, method, params))
                input.newLine()
                input.flush()
            }
        } catch (error: IOException) {
            end(error.message ?: "it can't be reached")
        }
        ended?.let { stopped ->
            waiting.remove(id)
            answer.completeExceptionally(stopped)
        }
        return parse(answer.await(), type)
    }

    private fun end(
        reason: String,
        stop: Boolean = true,
    ) {
        if (ended != null) return
        val stopped = IOException("The Axle daemon stopped: $reason")
        ended = stopped
        waiting.values.forEach { it.completeExceptionally(stopped) }
        waiting.clear()
        if (stop) process.destroy()
    }

    override fun close() {
        if (ended == null) {
            try {
                synchronized(input) {
                    input.write(gson.toJson(mapOf("jsonrpc" to "2.0", "method" to "exit")))
                    input.newLine()
                    input.close()
                }
            } catch (_: IOException) {
                end("it was closed")
            }
        }
        end("it was closed", stop = false)
    }
}
