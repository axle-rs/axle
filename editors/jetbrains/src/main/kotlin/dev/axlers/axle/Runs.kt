package dev.axlers.axle

import com.intellij.execution.ExecutionException
import com.intellij.execution.Executor
import com.intellij.execution.ProgramRunnerUtil
import com.intellij.execution.RunManager
import com.intellij.execution.configurations.CommandLineState
import com.intellij.execution.configurations.ConfigurationFactory
import com.intellij.execution.configurations.ConfigurationTypeBase
import com.intellij.execution.configurations.ConfigurationTypeUtil
import com.intellij.execution.configurations.RunConfiguration
import com.intellij.execution.configurations.RunConfigurationBase
import com.intellij.execution.configurations.RunConfigurationOptions
import com.intellij.execution.configurations.RunProfileState
import com.intellij.execution.configurations.RuntimeConfigurationError
import com.intellij.execution.executors.DefaultRunExecutor
import com.intellij.execution.process.KillableColoredProcessHandler
import com.intellij.execution.process.ProcessEvent
import com.intellij.execution.process.ProcessHandler
import com.intellij.execution.process.ProcessListener
import com.intellij.execution.process.ProcessTerminatedListener
import com.intellij.execution.runners.ExecutionEnvironment
import com.intellij.openapi.options.SettingsEditor
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.ui.components.JBCheckBox
import com.intellij.ui.components.JBTextField
import com.intellij.ui.dsl.builder.AlignX
import com.intellij.ui.dsl.builder.panel
import javax.swing.JComponent

class AxleRunConfigurationType :
    ConfigurationTypeBase(ID, "Axle", "Run an Axle task", AxleIcons.Axle) {
    init {
        addFactory(AxleRunConfigurationFactory(this))
    }

    companion object {
        const val ID = "AxleRunConfiguration"

        fun getInstance(): AxleRunConfigurationType =
            ConfigurationTypeUtil.findConfigurationType(AxleRunConfigurationType::class.java)
    }
}

class AxleRunConfigurationFactory(type: AxleRunConfigurationType) : ConfigurationFactory(type) {
    override fun getId(): String = "Axle"

    override fun createTemplateConfiguration(project: IdeProject): RunConfiguration =
        AxleRunConfiguration(project, this, "Axle")

    override fun getOptionsClass(): Class<AxleRunOptions> = AxleRunOptions::class.java
}

class AxleRunOptions : RunConfigurationOptions() {
    var task by string()
    var only by property(false)
}

class AxleRunConfiguration(project: IdeProject, factory: ConfigurationFactory, name: String) :
    RunConfigurationBase<AxleRunOptions>(project, factory, name) {
    override fun getOptions(): AxleRunOptions = super.getOptions() as AxleRunOptions

    var task: String
        get() = options.task.orEmpty()
        set(value) {
            options.task = value
        }

    var only: Boolean
        get() = options.only
        set(value) {
            options.only = value
        }

    override fun getConfigurationEditor(): SettingsEditor<AxleRunConfiguration> = AxleRunEditor()

    override fun checkConfiguration() {
        if (task.isBlank()) throw RuntimeConfigurationError("Choose the task to run.")
    }

    override fun getState(executor: Executor, environment: ExecutionEnvironment): RunProfileState {
        val state = AxleState.getInstance(project)
        val axle =
            state.axle
                ?: throw ExecutionException(
                    "Axle isn't installed in this repository. Set it up from the Axle tool window."
                )
        return object : CommandLineState(environment) {
            override fun startProcess(): ProcessHandler {
                val handler = KillableColoredProcessHandler(axle.run(task, only))
                ProcessTerminatedListener.attach(handler)
                handler.addProcessListener(
                    object : ProcessListener {
                        override fun processTerminated(event: ProcessEvent) {
                            state.refresh()
                        }
                    }
                )
                return handler
            }
        }
    }
}

class AxleRunEditor : SettingsEditor<AxleRunConfiguration>() {
    private val task = JBTextField()
    private val only = JBCheckBox("Without the tasks it depends on (--only)")

    override fun resetEditorFrom(configuration: AxleRunConfiguration) {
        task.text = configuration.task
        only.isSelected = configuration.only
    }

    override fun applyEditorTo(configuration: AxleRunConfiguration) {
        configuration.task = task.text.trim()
        configuration.only = only.isSelected
    }

    override fun createEditor(): JComponent = panel {
        row("Task:") {
            cell(task)
                .align(AlignX.FILL)
                .comment("A task name such as build, or one package's task such as web#build")
        }
        row { cell(only) }
    }
}

fun runTask(project: IdeProject, name: String, only: Boolean) {
    val manager = RunManager.getInstance(project)
    val settings =
        manager.createConfiguration(
            if (only) "$name --only" else name,
            AxleRunConfigurationType.getInstance().configurationFactories.single(),
        )
    val configuration = settings.configuration as AxleRunConfiguration
    configuration.task = name
    configuration.only = only
    val existing =
        manager.findConfigurationByTypeAndName(AxleRunConfigurationType.ID, settings.name)?.takeIf {
            val found = it.configuration as? AxleRunConfiguration
            found?.task == name && found.only == only
        }
    val chosen =
        existing
            ?: settings.also {
                it.isTemporary = true
                manager.setTemporaryConfiguration(it)
            }
    manager.selectedConfiguration = chosen
    ProgramRunnerUtil.executeConfiguration(chosen, DefaultRunExecutor.getRunExecutorInstance())
}
