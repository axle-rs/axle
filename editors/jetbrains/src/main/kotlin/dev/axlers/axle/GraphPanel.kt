package dev.axlers.axle

import com.intellij.ide.ui.UISettings
import com.intellij.openapi.editor.colors.EditorColorsManager
import com.intellij.openapi.project.Project as IdeProject
import com.intellij.openapi.util.text.StringUtil
import com.intellij.openapi.wm.ToolWindowManager
import com.intellij.ui.JBColor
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

private val PAGE = JBColor(Color(0xF9F9FB), Color(0x111113))
private val DOTS = JBColor(Color(0xD8D8DF), Color(0x26262B))
private val CARD = JBColor(Color(0xFFFFFF), Color(0x1A1A1E))
private val RAISED = JBColor(Color(0xF0F0F4), Color(0x252529))
private val LINE = JBColor(Color(0xE6E6EB), Color(0x252529))
private val BORDER = JBColor(Color(0xD6D6DD), Color(0x35353B))
private val EDGE = JBColor(Color(0xB4B4BE), Color(0x55555C))
private val TEXT = JBColor(Color(0x141419), Color(0xF7F7F9))
private val MUTED = JBColor(Color(0x6A6A75), Color(0x93939C))
private val ACCENT = JBColor(Color(0x6D3FDB), Color(0x9F7FF7))
private val RING = JBColor(Color(109, 63, 219, 50), Color(159, 127, 247, 70))

class GraphPanel(
    private val project: IdeProject,
    private val name: String,
    private val drawn: Layout,
) : JPanel() {
    private val width = JBUI.scale(232)
    private val height = JBUI.scale(52)
    private val across = JBUI.scale(72)
    private val down = JBUI.scale(16)
    private val margin = JBUI.scale(32)
    private val header = JBUI.scale(48)
    private val arc = JBUI.scale(8).toFloat()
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
            dots(g)
            top(g)
            drawn.lines.filter { !lit(it) }.forEach { edge(g, it, EDGE, 1.5f) }
            drawn.lines.filter { lit(it) }.forEach { edge(g, it, ACCENT, 2f) }
            drawn.placed.forEach { task(g, it) }
        } finally {
            g.dispose()
        }
    }

    private fun lit(line: Line) = hovered != null && (line.from == hovered || line.to == hovered)

    private fun dots(g: Graphics2D) {
        val step = JBUI.scale(20)
        val size = JBUIScale.scale(1.6f)
        g.color = DOTS
        val clip = g.clipBounds ?: Rectangle(0, 0, getWidth(), getHeight())
        var x = (clip.x / step) * step + step / 2
        while (x < clip.x + clip.width) {
            var y = maxOf(header, (clip.y / step) * step) + step / 2
            while (y < clip.y + clip.height) {
                g.fill(Ellipse2D.Float(x - size / 2, y - size / 2, size, size))
                y += step
            }
            x += step
        }
    }

    private fun top(g: Graphics2D) {
        g.color = PAGE
        g.fillRect(0, 0, getWidth(), header)
        g.color = LINE
        g.fillRect(0, header - JBUI.scale(1), getWidth(), JBUI.scale(1))
        val left = JBUI.scale(16)
        val middle = header / 2
        glyph(g, left, middle)
        var x = left + JBUI.scale(26)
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
        val unit = JBUIScale.scale(1f) * 16f / 24f
        val x = { value: Float -> left + value * unit }
        val y = { value: Float -> middle - 8 * JBUIScale.scale(1f) + value * unit }
        g.color = ACCENT
        g.stroke = BasicStroke(JBUIScale.scale(1.3f), BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND)
        val radius = 2.5f * unit
        listOf(5f to 6f, 5f to 18f, 19f to 12f).forEach { (cx, cy) ->
            g.draw(Ellipse2D.Float(x(cx) - radius, y(cy) - radius, 2 * radius, 2 * radius))
        }
        val path = Path2D.Float()
        path.moveTo(x(7.5f), y(6f))
        path.curveTo(x(12.5f), y(6f), x(11.5f), y(12f), x(16.5f), y(12f))
        path.moveTo(x(7.5f), y(18f))
        path.curveTo(x(12.5f), y(18f), x(11.5f), y(12f), x(16.5f), y(12f))
        g.draw(path)
    }

    private fun edge(g: Graphics2D, line: Line, color: Color, width: Float) {
        val from = box(line.from)
        val to = box(line.to)
        val startX = (from.x + from.width).toDouble()
        val endX = to.x - JBUIScale.scale(1f).toDouble()
        val middle = (startX + endX) / 2
        g.color = color
        g.stroke =
            BasicStroke(JBUIScale.scale(width), BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND)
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
        if (hover) {
            g.color = RING
            val spread = JBUIScale.scale(3f)
            g.fill(
                RoundRectangle2D.Float(
                    shape.x - spread,
                    shape.y - spread,
                    shape.width + 2 * spread,
                    shape.height + 2 * spread,
                    arc + 2 * spread,
                    arc + 2 * spread,
                )
            )
        }
        g.color = CARD
        g.fill(shape)
        g.color = if (hover) ACCENT else BORDER
        g.stroke =
            if (placed.task.persistent) {
                BasicStroke(
                    JBUIScale.scale(1f),
                    BasicStroke.CAP_BUTT,
                    BasicStroke.JOIN_ROUND,
                    10f,
                    floatArrayOf(JBUIScale.scale(4f), JBUIScale.scale(3f)),
                    0f,
                )
            } else {
                BasicStroke(JBUIScale.scale(1f))
            }
        g.draw(shape)
        val button = run(placed)
        val left = box.x + JBUI.scale(14)
        val room = button.x - left - JBUI.scale(6)
        g.font = JBFont.label().asBold()
        val bold = g.fontMetrics
        g.font =
            Font(
                EditorColorsManager.getInstance().globalScheme.editorFontName,
                Font.PLAIN,
                JBFont.small().size,
            )
        val script = g.fontMetrics
        val gap = JBUI.scale(2)
        val top = box.y + (box.height - bold.height - script.height - gap) / 2
        g.font = JBFont.label().asBold()
        g.color = TEXT
        g.drawString(fit(placed.task.`package`, room, bold.charWidth('m')), left, top + bold.ascent)
        g.font =
            Font(
                EditorColorsManager.getInstance().globalScheme.editorFontName,
                Font.PLAIN,
                JBFont.small().size,
            )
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
                    arc - 2,
                    arc - 2,
                )
            )
        }
        val size = JBUI.scale(8)
        val x = button.centerX.toInt() - size / 2 + JBUI.scale(1)
        val y = button.centerY.toInt()
        g.color = if (hover) ACCENT else MUTED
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
