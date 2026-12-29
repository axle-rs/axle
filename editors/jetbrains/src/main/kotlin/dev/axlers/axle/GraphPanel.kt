package dev.axlers.axle

import com.intellij.ide.ui.UISettings
import com.intellij.openapi.editor.colors.EditorColorsManager
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.util.text.StringUtil
import com.intellij.openapi.wm.ToolWindowManager
import com.intellij.ui.components.JBScrollPane
import com.intellij.ui.content.ContentFactory
import com.intellij.ui.scale.JBUIScale
import com.intellij.util.ui.JBFont
import com.intellij.util.ui.JBUI
import java.awt.BasicStroke
import java.awt.Color
import java.awt.Cursor
import java.awt.Dimension
import java.awt.Font
import java.awt.Graphics
import java.awt.Graphics2D
import java.awt.Point
import java.awt.Polygon
import java.awt.Rectangle
import java.awt.RenderingHints
import java.awt.event.MouseAdapter
import java.awt.event.MouseEvent
import java.awt.geom.CubicCurve2D
import java.awt.geom.Ellipse2D
import java.awt.geom.Path2D
import java.awt.geom.RoundRectangle2D
import javax.swing.JPanel

private const val GRAPH_TAB = "Graph"

private val PAGE = Color(0xF7F7F8)
private val PANEL = Color(0xFFFFFF)
private val RAISED = Color(0xF4F4F5)
private val LINE = Color(0xECECEE)
private val BORDER = Color(0xDADADD)
private val TEXT = Color(0x0A0A0B)
private val MUTED = Color(0x6B6B76)

class GraphPanel(
    private val project: IdeProject,
    private val name: String,
    private val drawn: Layout,
) : JPanel() {
    private val width = JBUI.scale(232)
    private val height = JBUI.scale(52)
    private val across = JBUI.scale(72)
    private val down = JBUI.scale(16)
    private val inset = JBUI.scale(20)
    private val margin = JBUI.scale(52)
    private val header = JBUI.scale(60)
    private val arc = JBUI.scale(20).toFloat()
    private val corner = JBUI.scale(36).toFloat()
    private val runSize = JBUI.scale(28)
    private var hovered: Placed? = null

    init {
        background = PAGE
        toolTipText = ""
        val mouse =
            object : MouseAdapter() {
                override fun mouseClicked(event: MouseEvent) {
                    val placed = at(event) ?: return
                    if (run(placed).contains(event.point)) {
                        runTask(project, placed.task.task, false)
                    } else {
                        val repository = AxleState.getInstance(project).repository ?: return
                        find(repository, placed.task.task)
                            ?.let { definition(project, it.task.definedAt) }
                            ?.navigate(true)
                    }
                }

                override fun mouseMoved(event: MouseEvent) {
                    val placed = at(event)
                    if (placed != hovered)
                        cursor =
                            if (placed == null) Cursor.getDefaultCursor()
                            else Cursor.getPredefinedCursor(Cursor.HAND_CURSOR)
                    if (placed != null || hovered != null) repaint()
                    hovered = placed
                }

                override fun mouseExited(event: MouseEvent) {
                    hovered = null
                    repaint()
                }
            }
        addMouseListener(mouse)
        addMouseMotionListener(mouse)
    }

    private fun box(placed: Placed) =
        Rectangle(
            margin + placed.column * (width + across),
            header + margin + placed.row * (height + down),
            width,
            height,
        )

    private fun run(placed: Placed): Rectangle {
        val box = box(placed)
        return Rectangle(
            box.x + box.width - runSize - JBUI.scale(10),
            box.y + (box.height - runSize) / 2,
            runSize,
            runSize,
        )
    }

    private fun at(event: MouseEvent) = drawn.placed.find { box(it).contains(event.point) }

    override fun getToolTipText(event: MouseEvent): String? {
        val placed = at(event) ?: return null
        return html(
            listOf(
                if (run(placed).contains(event.point)) "Run ${placed.task.task}"
                else placed.task.task
            )
        )
    }

    override fun getPreferredSize() =
        Dimension(
            maxOf(width, drawn.columns * (width + across) - across) + 2 * margin,
            maxOf(height, drawn.rows * (height + down) - down) + 2 * margin + header,
        )

    override fun paintComponent(graphics: Graphics) {
        super.paintComponent(graphics)
        val g = graphics.create() as Graphics2D
        try {
            g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON)
            g.setRenderingHint(RenderingHints.KEY_STROKE_CONTROL, RenderingHints.VALUE_STROKE_PURE)
            UISettings.setupAntialiasing(g)
            top(g)
            card(g)
            drawn.lines.filter { !lit(it) }.forEach { edge(g, it, BORDER) }
            drawn.lines.filter { lit(it) }.forEach { edge(g, it, TEXT) }
            drawn.placed.forEach { task(g, it) }
        } finally {
            g.dispose()
        }
    }

    private fun lit(line: Line) = hovered != null && (line.from == hovered || line.to == hovered)

    private fun card(g: Graphics2D) {
        val shape =
            RoundRectangle2D.Float(
                inset.toFloat(),
                (header + inset).toFloat(),
                (getWidth() - 2 * inset).toFloat(),
                (getHeight() - header - 2 * inset).toFloat(),
                corner,
                corner,
            )
        g.color = PANEL
        g.fill(shape)
        g.color = LINE
        g.stroke = BasicStroke(JBUIScale.scale(1f))
        g.draw(shape)
    }

    private fun top(g: Graphics2D) {
        g.color = PANEL
        g.fillRect(0, 0, getWidth(), header)
        g.color = LINE
        g.fillRect(0, header - JBUI.scale(1), getWidth(), JBUI.scale(1))
        val left = JBUI.scale(20)
        val middle = header / 2
        glyph(g, left, middle)
        var x = left + JBUI.scale(32)
        g.font = JBFont.label().asBold()
        val metrics = g.fontMetrics
        val baseline = middle + (metrics.ascent - metrics.descent) / 2
        g.color = TEXT
        g.drawString("Task graph", x, baseline)
        x += metrics.stringWidth("Task graph") + JBUI.scale(10)
        g.font = JBFont.label()
        g.color = BORDER
        g.drawString("/", x, baseline)
        x += g.fontMetrics.stringWidth("/") + JBUI.scale(10)
        g.color = MUTED
        g.drawString(name, x, baseline)
        val count = "${drawn.placed.size} ${if (drawn.placed.size == 1) "task" else "tasks"}"
        g.font = JBFont.small()
        g.drawString(count, getWidth() - left - g.fontMetrics.stringWidth(count), baseline)
    }

    private fun glyph(g: Graphics2D, left: Int, middle: Int) {
        val unit = JBUIScale.scale(22f) / 40f
        val x = { value: Float -> left + value * unit }
        val y = { value: Float -> middle + (value - 20f) * unit }
        val dot = { cx: Float, cy: Float, radius: Float ->
            Ellipse2D.Float(x(cx - radius), y(cy - radius), 2 * radius * unit, 2 * radius * unit)
        }
        g.color = TEXT
        g.stroke = BasicStroke(3.2f * unit, BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND)
        val path = Path2D.Float()
        path.moveTo(x(11f), y(11f))
        path.curveTo(x(19f), y(11f), x(19f), y(20f), x(25f), y(20f))
        path.moveTo(x(11f), y(29f))
        path.curveTo(x(19f), y(29f), x(19f), y(20f), x(25f), y(20f))
        g.draw(path)
        g.fill(dot(9f, 11f, 5.8f))
        g.fill(dot(9f, 29f, 5.8f))
        g.draw(dot(31f, 20f, 5.6f))
        g.fill(dot(31f, 20f, 1.8f))
    }

    private fun edge(g: Graphics2D, line: Line, color: Color) {
        val from = box(line.from)
        val to = box(line.to)
        val startX = (from.x + from.width).toDouble()
        val endX = to.x - JBUIScale.scale(1f).toDouble()
        val middle = (startX + endX) / 2
        g.color = color
        g.stroke =
            BasicStroke(JBUIScale.scale(1.5f), BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND)
        g.draw(
            CubicCurve2D.Double(
                startX,
                from.centerY,
                middle,
                from.centerY,
                middle,
                to.centerY,
                endX,
                to.centerY,
            )
        )
        val arrow = JBUIScale.scale(5f).toDouble()
        val head = Path2D.Double()
        head.moveTo(endX - arrow, to.centerY - arrow)
        head.lineTo(endX, to.centerY)
        head.lineTo(endX - arrow, to.centerY + arrow)
        g.draw(head)
    }

    private fun task(g: Graphics2D, placed: Placed) {
        val box = box(placed)
        val shape =
            RoundRectangle2D.Float(
                box.x.toFloat(),
                box.y.toFloat(),
                box.width.toFloat(),
                box.height.toFloat(),
                arc,
                arc,
            )
        val hover = placed == hovered
        g.color = PANEL
        g.fill(shape)
        g.color = if (hover) TEXT else BORDER
        g.stroke =
            if (placed.task.persistent) {
                BasicStroke(
                    JBUIScale.scale(1.5f),
                    BasicStroke.CAP_BUTT,
                    BasicStroke.JOIN_ROUND,
                    10f,
                    floatArrayOf(JBUIScale.scale(4f), JBUIScale.scale(3f)),
                    0f,
                )
            } else {
                BasicStroke(JBUIScale.scale(1.5f))
            }
        g.draw(shape)
        val button = run(placed)
        val left = box.x + JBUI.scale(14)
        val room = button.x - left - JBUI.scale(6)
        g.font = JBFont.label().asBold()
        val bold = g.fontMetrics
        val mono =
            Font(
                EditorColorsManager.getInstance().globalScheme.editorFontName,
                Font.PLAIN,
                JBFont.small().size,
            )
        g.font = mono
        val script = g.fontMetrics
        val gap = JBUI.scale(2)
        val top = box.y + (box.height - bold.height - script.height - gap) / 2
        g.font = JBFont.label().asBold()
        g.color = TEXT
        g.drawString(fit(placed.task.`package`, room, bold.charWidth('m')), left, top + bold.ascent)
        g.font = mono
        g.color = MUTED
        g.drawString(
            fit(placed.task.script, room, script.charWidth('m')),
            left,
            top + bold.height + gap + script.ascent,
        )
        if (hover && button.contains(mouse())) {
            g.color = RAISED
            g.fill(
                RoundRectangle2D.Float(
                    button.x.toFloat(),
                    button.y.toFloat(),
                    button.width.toFloat(),
                    button.height.toFloat(),
                    arc * 0.6f,
                    arc * 0.6f,
                )
            )
        }
        val size = JBUI.scale(8)
        val x = button.centerX.toInt() - size / 2 + JBUI.scale(1)
        val y = button.centerY.toInt()
        g.color = if (hover) TEXT else MUTED
        g.fill(
            Polygon(
                intArrayOf(x, x, x + size),
                intArrayOf(y - size / 2 - 1, y + size / 2 + 1, y),
                3,
            )
        )
    }

    private fun mouse() = mousePosition ?: Point(-1, -1)

    private fun fit(text: String, room: Int, letter: Int) =
        StringUtil.trimMiddle(text, (room / letter.coerceAtLeast(1)).coerceAtLeast(4))
}

fun showGraph(project: IdeProject, name: String) =
    ask(
        project,
        "Asking Axle for the graph of $name",
        { it.json<Graph>("graph", name, "--format", "json") },
    ) { graph ->
        val window = ToolWindowManager.getInstance(project).getToolWindow(TOOL_WINDOW) ?: return@ask
        val contents = window.contentManager
        contents.contents
            .filter { it.tabName.startsWith(GRAPH_TAB) }
            .forEach { contents.removeContent(it, true) }
        val panel = GraphPanel(project, name, layout(graph.tasks))
        val content =
            ContentFactory.getInstance()
                .createContent(
                    JBScrollPane(panel).apply { border = JBUI.Borders.empty() },
                    "$GRAPH_TAB: $name",
                    false,
                )
        contents.addContent(content)
        contents.setSelectedContent(content)
        window.show()
    }
