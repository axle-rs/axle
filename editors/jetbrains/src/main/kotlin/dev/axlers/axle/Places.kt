package dev.axlers.axle

private fun inside(folder: String, file: String) =
    folder == "." || file == folder || file.startsWith("$folder/")

fun owner(repository: Repository, file: String): Project? =
    repository.packages.filter { inside(it.path, file) }.maxByOrNull { it.path.length }

data class Defined(val project: Project, val task: Task) {
    val name: String
        get() = "${project.name}#${task.name}"
}

fun definedIn(repository: Repository, file: String): List<Defined> =
    repository.packages.flatMap { project ->
        project.tasks.filter { it.definedAt?.file == file }.map { Defined(project, it) }
    }

fun find(repository: Repository, name: String): Defined? {
    val (project, task) = name.split('#', limit = 2).takeIf { it.size == 2 } ?: return null
    val found = repository.packages.find { it.name == project } ?: return null
    return found.tasks.find { it.name == task }?.let { Defined(found, it) }
}

fun taskNames(repository: Repository): List<String> =
    repository.packages.flatMap { project -> project.tasks.map { it.name } }.distinct().sorted()
