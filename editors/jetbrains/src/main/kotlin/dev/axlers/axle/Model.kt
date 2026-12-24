package dev.axlers.axle

import com.google.gson.Gson
import com.google.gson.JsonObject
import com.google.gson.JsonParseException
import com.google.gson.JsonParser

const val FORMAT_VERSION = 1
const val PAGES = "https://axlers.dev/docs/messages/"
const val PLUGIN_ID = "dev.axlers.axle"
const val CONFIG = "axle.toml"
const val PACKAGE = "@axle-rs/axle"
const val NOT_INSTALLED = "Axle isn't installed in this repository."
const val NO_MESSAGE = "Axle failed without a message"

fun versionMessage(version: String): String = "Axle $version"

data class Location(val file: String, val line: Int)

data class Task(
    val name: String,
    val command: String?,
    val persistent: Boolean,
    val cache: Boolean,
    val definedAt: Location?,
    val description: String? = null,
)

data class Project(
    val name: String,
    val path: String,
    val kind: String,
    val scripts: List<String>,
    val dependencies: List<String>,
    val tasks: List<Task>,
)

data class Repository(val packageManager: String, val packages: List<Project>)

data class Planned(
    val task: String,
    val `package`: String,
    val script: String,
    val folder: String,
    val persistent: Boolean,
    val waitsFor: List<String>,
)

data class Graph(val tasks: List<Planned>)

data class LastRun(val at: Long, val durationMs: Long, val hash: String)

data class Rehearsed(
    val task: String,
    val `package`: String,
    val script: String,
    val folder: String,
    val persistent: Boolean,
    val waitsFor: List<String>,
    val hash: String?,
    val cache: String,
    val lastRun: LastRun?,
)

data class Rehearsal(val tasks: List<Rehearsed>)

class AxleException(message: String, val page: String? = null, val hint: String? = null) :
    Exception(message)

private val gson = Gson()

private fun failure(found: JsonObject): AxleException {
    val message = found.get("message")?.takeIf { it.isJsonPrimitive }?.asString
    val code = found.get("code")?.takeIf { it.isJsonPrimitive }?.asString
    val hint = found.get("hint")?.takeIf { it.isJsonPrimitive }?.asString?.ifEmpty { null }
    return AxleException(
        message ?: NO_MESSAGE,
        code?.let { "$PAGES$it/" },
        hint,
    )
}

private fun read(text: String): JsonObject {
    val first = text.trim().lineSequence().firstOrNull().orEmpty()
    val parsed =
        runCatching { JsonParser.parseString(text) }.getOrNull()
            ?: runCatching { JsonParser.parseString(first) }.getOrNull()
            ?: throw AxleException("Axle printed something that isn't JSON: $first")
    if (!parsed.isJsonObject) throw AxleException("Axle printed JSON without an object")
    return parsed.asJsonObject
}

fun <T> parse(text: String, type: Class<T>): T {
    val found = read(text)
    if (found.get("event")?.takeIf { it.isJsonPrimitive }?.asString == "error") throw failure(found)
    found.get("error")?.takeIf { it.isJsonObject }?.let { throw failure(it.asJsonObject) }
    val version =
        found
            .get("formatVersion")
            ?.takeIf { it.isJsonPrimitive && it.asJsonPrimitive.isNumber }
            ?.asInt
    if (version != FORMAT_VERSION) {
        throw AxleException(
            "This version of Axle prints format $version, but the plugin reads format $FORMAT_VERSION. Update the Axle plugin."
        )
    }
    return try {
        gson.fromJson(found, type)
    } catch (error: JsonParseException) {
        throw AxleException("Axle printed JSON the plugin can't read: ${error.message}")
    }
}

inline fun <reified T> parse(text: String): T = parse(text, T::class.java)
