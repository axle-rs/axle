package dev.axlers.axle

import com.intellij.openapi.components.BaseState
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.SimplePersistentStateComponent
import com.intellij.openapi.components.State
import com.intellij.openapi.components.Storage
import com.intellij.openapi.components.StoragePathMacros
import com.intellij.openapi.components.service
import com.intellij.openapi.fileChooser.FileChooserDescriptorFactory
import com.intellij.openapi.options.BoundConfigurable
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.ui.DialogPanel
import com.intellij.ui.dsl.builder.AlignX
import com.intellij.ui.dsl.builder.bindText
import com.intellij.ui.dsl.builder.panel

class AxleOptions : BaseState() {
    var path by string()
}

@Service(Service.Level.PROJECT)
@State(name = "Axle", storages = [Storage(StoragePathMacros.WORKSPACE_FILE)])
class AxleSettings : SimplePersistentStateComponent<AxleOptions>(AxleOptions()) {
    var path: String
        get() = state.path.orEmpty()
        set(value) {
            state.path = value.trim().ifEmpty { null }
        }

    companion object {
        fun getInstance(project: IdeProject): AxleSettings = project.service()
    }
}

class AxleConfigurable(private val project: IdeProject) : BoundConfigurable("Axle") {
    override fun createPanel(): DialogPanel {
        val settings = AxleSettings.getInstance(project)
        return panel {
            row("Axle binary:") {
                textFieldWithBrowseButton(
                        FileChooserDescriptorFactory.singleFile().withTitle("Axle Binary"),
                        project,
                    )
                    .align(AlignX.FILL)
                    .bindText(settings::path)
                    .comment(
                        "Leave empty to use AXLE_BINARY, then the binary of the @axle-rs/axle package the repository installs, " +
                            "then axle on the PATH. A relative path starts at the project's folder."
                    )
            }
        }
    }

    override fun apply() {
        super.apply()
        AxleState.getInstance(project).refresh()
    }
}
