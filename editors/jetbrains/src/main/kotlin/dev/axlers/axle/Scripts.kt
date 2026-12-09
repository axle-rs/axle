package dev.axlers.axle

import com.intellij.execution.lineMarker.RunLineMarkerContributor
import com.intellij.json.psi.JsonFile
import com.intellij.json.psi.JsonProperty
import com.intellij.json.psi.JsonStringLiteral
import com.intellij.psi.PsiElement

fun script(element: PsiElement): Defined? {
    val literal = element.parent as? JsonStringLiteral ?: return null
    val property = literal.parent as? JsonProperty ?: return null
    if (property.nameElement != literal) return null
    val scripts = property.parent?.parent as? JsonProperty ?: return null
    val file = scripts.parent?.parent as? JsonFile ?: return null
    if (scripts.name != "scripts" || file.name != "package.json") return null
    val state = AxleState.getInstance(element.project)
    val repository = state.repository ?: return null
    val root = state.root ?: return null
    val path = file.virtualFile?.let { relative(root, it) } ?: return null
    return definedIn(repository, path).find { it.task.name == property.name }
}

class AxleRunLineMarker : RunLineMarkerContributor() {
    override fun getInfo(element: PsiElement): Info? {
        if (element.firstChild != null) return null
        val defined = script(element) ?: return null
        val rehearsed = AxleState.getInstance(element.project).rehearsal(defined)
        val tooltip =
            listOf(
                    "Run ${defined.name} with Axle",
                    description(rehearsed, System.currentTimeMillis()),
                )
                .filter { it.isNotEmpty() }
                .joinToString(" · ")
        return Info(
            cacheIcon(cacheState(rehearsed)),
            arrayOf(RunScriptAction(defined.name, false), RunScriptAction(defined.name, true)),
        ) {
            tooltip
        }
    }
}
