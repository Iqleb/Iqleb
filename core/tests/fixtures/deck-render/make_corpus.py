import copy
import hashlib
import json
import sys
from pathlib import Path

from lxml import etree
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.dml.color import RGBColor
from pptx.enum.chart import XL_CHART_TYPE
from pptx.enum.shapes import MSO_CONNECTOR, MSO_SHAPE
from pptx.enum.text import PP_ALIGN
from pptx.util import Emu, Inches, Pt

A = "http://schemas.openxmlformats.org/drawingml/2006/main"
NS = {"a": A}
OUT = Path(sys.argv[1])
OUT.mkdir(parents=True, exist_ok=True)


def new(widescreen=True):
    deck = Presentation()
    if widescreen:
        deck.slide_width = Inches(13.333)
        deck.slide_height = Inches(7.5)
    return deck


def blank(deck):
    return deck.slides.add_slide(deck.slide_layouts[6])


def box(slide, x, y, w, h, text="", size=18, font=None, bold=False, italic=False, color=None, align=None):
    shape = slide.shapes.add_textbox(Inches(x), Inches(y), Inches(w), Inches(h))
    frame = shape.text_frame
    frame.word_wrap = True
    paragraph = frame.paragraphs[0]
    if align is not None:
        paragraph.alignment = align
    run = paragraph.add_run()
    run.text = text
    run.font.size = Pt(size)
    run.font.bold = bold
    run.font.italic = italic
    if font:
        run.font.name = font
    if color:
        run.font.color.rgb = RGBColor(*color)
    return shape


def add_paragraph(shape, text, size=18, font=None, **kw):
    paragraph = shape.text_frame.add_paragraph()
    run = paragraph.add_run()
    run.text = text
    run.font.size = Pt(size)
    if font:
        run.font.name = font
    if "align" in kw:
        paragraph.alignment = kw["align"]
    return paragraph


def autoshape(slide, kind, x, y, w, h, fill=(79, 129, 189), line=None, line_width=None):
    shape = slide.shapes.add_shape(kind, Inches(x), Inches(y), Inches(w), Inches(h))
    shape.fill.solid()
    shape.fill.fore_color.rgb = RGBColor(*fill)
    if line:
        shape.line.color.rgb = RGBColor(*line)
        shape.line.width = Pt(line_width or 1)
    else:
        shape.line.fill.background()
    shape.shadow.inherit = False
    return shape


def set_rtl(paragraph, rtl=True):
    properties = paragraph._p.get_or_add_pPr()
    properties.set("rtl", "1" if rtl else "0")
    if rtl and "algn" not in properties.attrib:
        properties.set("algn", "r")


def bullet(paragraph, char=None, auto=None, margin=342900, indent=-342900):
    properties = paragraph._p.get_or_add_pPr()
    properties.set("marL", str(margin))
    properties.set("indent", str(indent))
    for child in list(properties):
        if child.tag.endswith(("buNone", "buChar", "buAutoNum")):
            properties.remove(child)
    if char is not None:
        element = etree.SubElement(properties, f"{{{A}}}buChar")
        element.set("char", char)
    if auto is not None:
        element = etree.SubElement(properties, f"{{{A}}}buAutoNum")
        element.set("type", auto)


def frame_attr(shape, **attrs):
    xfrm = shape._element.spPr.find("a:xfrm", NS)
    for key, value in attrs.items():
        xfrm.set(key, str(value))


def save(deck, name):
    path = OUT / f"{name}.pptx"
    deck.save(path)
    return path


def png_bytes(path, width, height, pixel):
    from PIL import Image

    image = Image.new("RGBA", (width, height))
    image.putdata([pixel(x, y) for y in range(height) for x in range(width)])
    image.save(path)
    return path


def deck_presets():
    deck = new()
    slide = blank(deck)
    kinds = [
        MSO_SHAPE.RECTANGLE, MSO_SHAPE.ROUNDED_RECTANGLE, MSO_SHAPE.OVAL, MSO_SHAPE.ISOSCELES_TRIANGLE,
        MSO_SHAPE.RIGHT_TRIANGLE, MSO_SHAPE.DIAMOND, MSO_SHAPE.PARALLELOGRAM, MSO_SHAPE.TRAPEZOID,
        MSO_SHAPE.REGULAR_PENTAGON, MSO_SHAPE.HEXAGON, MSO_SHAPE.OCTAGON, MSO_SHAPE.STAR_5_POINT,
        MSO_SHAPE.RIGHT_ARROW, MSO_SHAPE.LEFT_ARROW, MSO_SHAPE.UP_ARROW, MSO_SHAPE.DOWN_ARROW, MSO_SHAPE.CHEVRON,
    ]
    for index, kind in enumerate(kinds):
        x = 0.6 + (index % 6) * 2.1
        y = 0.8 + (index // 6) * 2.3
        autoshape(slide, kind, x, y, 1.8, 1.5, fill=(40 + index * 12, 90, 200 - index * 8), line=(0, 0, 0), line_width=1.5)
    return deck


def deck_fills():
    deck = new()
    slide = blank(deck)
    for index, color in enumerate([(255, 0, 0), (0, 128, 0), (0, 0, 255), (255, 192, 0), (112, 48, 160), (0, 0, 0)]):
        autoshape(slide, MSO_SHAPE.RECTANGLE, 0.6 + index * 2.1, 1.0, 1.8, 1.2, fill=color)
    for index, width in enumerate([0.5, 1, 2, 4, 8, 12]):
        shape = slide.shapes.add_shape(MSO_SHAPE.RECTANGLE, Inches(0.7 + index * 2.1), Inches(3.0), Inches(1.6), Inches(1.0))
        shape.fill.background()
        shape.line.color.rgb = RGBColor(200, 0, 50)
        shape.line.width = Pt(width)
        shape.shadow.inherit = False
    return deck


def deck_overlap():
    deck = new()
    slide = blank(deck)
    for index, color in enumerate([(255, 0, 0), (0, 160, 0), (0, 0, 255), (255, 200, 0)]):
        autoshape(slide, MSO_SHAPE.RECTANGLE, 2 + index * 1.2, 1.5 + index * 0.8, 3.5, 2.5, fill=color, line=(0, 0, 0))
    autoshape(slide, MSO_SHAPE.OVAL, 4.5, 2.5, 3, 3, fill=(255, 255, 255), line=(0, 0, 0), line_width=3)
    return deck


def deck_lines():
    deck = new()
    slide = blank(deck)
    for index in range(6):
        connector = slide.shapes.add_connector(
            MSO_CONNECTOR.STRAIGHT, Inches(1), Inches(1 + index * 0.9), Inches(6 + index), Inches(1.6 + index * 0.9)
        )
        connector.line.width = Pt(1 + index)
        connector.line.color.rgb = RGBColor(30 * index, 60, 160)
    return deck


def deck_rotation():
    deck = new()
    slide = blank(deck)
    for index, angle in enumerate([0, 15, 30, 45, 90, 135, 180, 270]):
        shape = autoshape(slide, MSO_SHAPE.RECTANGLE, 0.9 + (index % 4) * 3.0, 1.0 + (index // 4) * 3.0, 2.2, 1.0, fill=(30 * index, 120, 220 - 20 * index))
        shape.rotation = angle
    box_shape = autoshape(slide, MSO_SHAPE.RECTANGLE, 5.5, 6.0, 3.0, 0.9, fill=(255, 255, 255), line=(0, 0, 0))
    box_shape.text_frame.text = "Rotated text"
    box_shape.text_frame.paragraphs[0].runs[0].font.color.rgb = RGBColor(0, 0, 0)
    box_shape.rotation = 20
    return deck


def deck_flips():
    deck = new()
    slide = blank(deck)
    for index, (h, v) in enumerate([(0, 0), (1, 0), (0, 1), (1, 1)]):
        shape = autoshape(slide, MSO_SHAPE.RIGHT_TRIANGLE, 1 + index * 3, 1.5, 2, 2, fill=(200, 60 * index, 60))
        if h:
            frame_attr(shape, flipH=1)
        if v:
            frame_attr(shape, flipV=1)
        arrow = autoshape(slide, MSO_SHAPE.RIGHT_ARROW, 1 + index * 3, 4.5, 2.2, 1.2, fill=(30, 100 + 40 * index, 200))
        if h:
            frame_attr(arrow, flipH=1)
    return deck


def deck_group():
    deck = new()
    slide = blank(deck)
    group = slide.shapes.add_group_shape()
    for index in range(3):
        child = group.shapes.add_shape(MSO_SHAPE.OVAL, Inches(2 + index * 1.5), Inches(2), Inches(2), Inches(2))
        child.fill.solid()
        child.fill.fore_color.rgb = RGBColor(80 * index, 100, 220 - 60 * index)
        child.line.color.rgb = RGBColor(0, 0, 0)
    return deck


def deck_text_sizes():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.7, 0.5, 11.5, 6.5, "Eight point", 8)
    for size in (10, 12, 14, 18, 24, 32, 40):
        add_paragraph(shape, f"Size {size} point text", size)
    return deck


def deck_text_wrap():
    deck = new()
    slide = blank(deck)
    sentence = "The quick brown fox jumps over the lazy dog while the five boxing wizards jump quickly. "
    for index, width in enumerate([2.5, 4.0, 5.5]):
        box(slide, 0.6 + sum([2.5, 4.0, 5.5][:index]) + index * 0.2, 0.8, width, 5.5, sentence * 3, 16)
    return deck


def deck_text_align():
    deck = new()
    slide = blank(deck)
    for index, align in enumerate([PP_ALIGN.LEFT, PP_ALIGN.CENTER, PP_ALIGN.RIGHT]):
        shape = box(slide, 1.0, 1.0 + index * 1.6, 11.0, 1.2, f"Alignment {index}", 28, align=align)
        shape.line.color.rgb = RGBColor(160, 160, 160)
    return deck


def deck_fonts():
    deck = new()
    slide = blank(deck)
    names = ["Calibri", "Calibri Light", "Arial", "Helvetica", "Times New Roman", "Courier New", "Segoe UI", "Cambria", "Unknown Face"]
    shape = box(slide, 0.7, 0.4, 12, 6.8, f"{names[0]}: Sphinx of black quartz", 24, font=names[0])
    for name in names[1:]:
        add_paragraph(shape, f"{name}: Sphinx of black quartz", 24, font=name)
    return deck


def deck_bold_italic():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.7, 0.6, 12, 6, "Regular Carlito text", 28, font="Calibri")
    for bold, italic in [(True, False), (False, True), (True, True)]:
        paragraph = add_paragraph(shape, f"Bold {bold} italic {italic} Calibri", 28, font="Calibri")
        paragraph.runs[0].font.bold = bold
        paragraph.runs[0].font.italic = italic
    paragraph = add_paragraph(shape, "Arial bold italic", 28, font="Arial")
    paragraph.runs[0].font.bold = True
    paragraph.runs[0].font.italic = True
    return deck


def deck_underline_colour():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.8, 1.0, 11.5, 5, "Underlined words here", 32, font="Calibri")
    shape.text_frame.paragraphs[0].runs[0].font.underline = True
    for color in [(255, 0, 0), (0, 128, 0), (0, 0, 255), (128, 0, 128)]:
        paragraph = add_paragraph(shape, "Coloured text line", 30, font="Calibri")
        paragraph.runs[0].font.color.rgb = RGBColor(*color)
    return deck


def deck_bullets():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.8, 0.8, 11, 5.5, "First bullet item", 28, font="Calibri")
    bullet(shape.text_frame.paragraphs[0], char="•")
    for text in ["Second bullet item that is long enough to wrap onto a second line of the box", "Third item"]:
        paragraph = add_paragraph(shape, text, 28, font="Calibri")
        bullet(paragraph, char="•")
    return deck


def deck_numbering():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.8, 0.8, 5.5, 5.5, "Alpha", 26, font="Calibri")
    bullet(shape.text_frame.paragraphs[0], auto="arabicPeriod")
    for text in ["Beta", "Gamma", "Delta"]:
        bullet(add_paragraph(shape, text, 26, font="Calibri"), auto="arabicPeriod")
    second = box(slide, 7.0, 0.8, 5.5, 5.5, "Alpha", 26, font="Calibri")
    bullet(second.text_frame.paragraphs[0], auto="alphaLcParenR")
    for text in ["Beta", "Gamma"]:
        bullet(add_paragraph(second, text, 26, font="Calibri"), auto="alphaLcParenR")
    return deck


def deck_indents():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.8, 0.8, 11, 5.5, "Flush left paragraph", 24, font="Calibri")
    for margin, indent in [(457200, 0), (914400, 0), (914400, -457200)]:
        paragraph = add_paragraph(shape, f"Margin {margin} indent {indent} with enough words to wrap around the line", 24, font="Calibri")
        properties = paragraph._p.get_or_add_pPr()
        properties.set("marL", str(margin))
        properties.set("indent", str(indent))
    return deck


def deck_autofit():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 6, 3, "Shrunk text " * 20, 28, font="Calibri")
    body = shape.text_frame._txBody.find("a:bodyPr", NS)
    for child in list(body):
        body.remove(child)
    fit = etree.SubElement(body, f"{{{A}}}normAutofit")
    fit.set("fontScale", "62500")
    fit.set("lnSpcReduction", "20000")
    return deck


def deck_tab():
    deck = new()
    slide = blank(deck)
    box(slide, 1, 1, 11, 2, "one\ttwo\tthree", 28, font="Calibri")
    return deck


def deck_table():
    deck = new()
    slide = blank(deck)
    table = slide.shapes.add_table(4, 3, Inches(1), Inches(1), Inches(9), Inches(3)).table
    for row in range(4):
        for column in range(3):
            cell = table.cell(row, column)
            cell.text = f"r{row}c{column}"
            cell.text_frame.paragraphs[0].runs[0].font.size = Pt(20)
    return deck


def deck_table_wide():
    deck = new()
    slide = blank(deck)
    table = slide.shapes.add_table(3, 6, Inches(0.5), Inches(1), Inches(12), Inches(2)).table
    for row in range(3):
        for column in range(6):
            cell = table.cell(row, column)
            cell.text = "long cell text wraps " * (1 + column % 3)
            cell.text_frame.paragraphs[0].runs[0].font.size = Pt(14)
    return deck


def deck_picture_png():
    deck = new()
    slide = blank(deck)
    path = OUT / "_tmp_quadrants.png"
    png_bytes(path, 2, 2, lambda x, y: [(255, 0, 0, 255), (0, 255, 0, 255), (0, 0, 255, 255), (255, 255, 0, 255)][y * 2 + x])
    slide.shapes.add_picture(str(path), Inches(1), Inches(1), Inches(4), Inches(4))
    gradient = OUT / "_tmp_gradient.png"
    png_bytes(gradient, 64, 32, lambda x, y: (x * 4, y * 8, 128, 255))
    slide.shapes.add_picture(str(gradient), Inches(6), Inches(1.5), Inches(6), Inches(3))
    return deck


def deck_picture_jpeg():
    deck = new()
    slide = blank(deck)
    from PIL import Image

    path = OUT / "_tmp_photo.jpg"
    image = Image.new("RGB", (80, 60))
    image.putdata([(x * 3, y * 4, (x + y) * 2) for y in range(60) for x in range(80)])
    image.save(path, quality=90)
    slide.shapes.add_picture(str(path), Inches(2), Inches(1), Inches(8), Inches(6))
    return deck


def deck_picture_transform():
    deck = new()
    slide = blank(deck)
    path = OUT / "_tmp_quadrants.png"
    png_bytes(path, 2, 2, lambda x, y: [(255, 0, 0, 255), (0, 255, 0, 255), (0, 0, 255, 255), (255, 255, 0, 255)][y * 2 + x])
    first = slide.shapes.add_picture(str(path), Inches(1), Inches(1.5), Inches(3), Inches(3))
    second = slide.shapes.add_picture(str(path), Inches(5), Inches(1.5), Inches(3), Inches(3))
    second.rotation = 90
    third = slide.shapes.add_picture(str(path), Inches(9), Inches(1.5), Inches(3), Inches(3))
    frame_attr(third, flipH=1)
    return deck


ARABIC = "مرحبا بكم في هذا العرض التقديمي"
HEBREW = "שלום וברוכים הבאים למצגת הזאת"


def deck_rtl_arabic():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 11, 2, ARABIC, 32, font="Arial")
    set_rtl(shape.text_frame.paragraphs[0])
    long = box(slide, 1, 3, 5.5, 3, (ARABIC + " ") * 4, 24, font="Arial")
    set_rtl(long.text_frame.paragraphs[0])
    return deck


def deck_rtl_hebrew():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 11, 2, HEBREW, 32, font="Arial")
    set_rtl(shape.text_frame.paragraphs[0])
    long = box(slide, 1, 3, 5.5, 3, (HEBREW + " ") * 4, 24, font="Arial")
    set_rtl(long.text_frame.paragraphs[0])
    return deck


def deck_rtl_mixed():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 11, 2, f"Iqleb {HEBREW} 2026 {ARABIC} end", 28, font="Arial")
    set_rtl(shape.text_frame.paragraphs[0])
    ltr = box(slide, 1, 3.5, 11, 2, f"Latin first {HEBREW} then Latin", 28, font="Arial")
    return deck


def deck_rtl_bullets():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 11, 5, HEBREW, 28, font="Arial")
    for paragraph in [shape.text_frame.paragraphs[0], add_paragraph(shape, ARABIC, 28, font="Arial")]:
        set_rtl(paragraph)
        bullet(paragraph, char="•")
    return deck


def deck_chart():
    deck = new()
    slide = blank(deck)
    data = CategoryChartData()
    data.categories = ["A", "B", "C"]
    data.add_series("S", (1, 3, 2))
    slide.shapes.add_chart(XL_CHART_TYPE.COLUMN_CLUSTERED, Inches(1), Inches(1), Inches(6), Inches(4), data)
    box(slide, 8, 1, 4, 1, "Text beside a chart", 24, font="Calibri")
    return deck


def deck_hidden():
    deck = new()
    for index in range(3):
        slide = blank(deck)
        box(slide, 1, 1, 8, 1.5, f"Slide {index + 1}", 40, font="Calibri")
        if index == 1:
            slide._element.set("show", "0")
    return deck


def deck_layouts():
    deck = new(widescreen=False)
    slide = deck.slides.add_slide(deck.slide_layouts[0])
    slide.shapes.title.text = "Presentation title"
    slide.placeholders[1].text = "A subtitle line"
    slide = deck.slides.add_slide(deck.slide_layouts[1])
    slide.shapes.title.text = "Content slide"
    frame = slide.placeholders[1].text_frame
    frame.text = "First point"
    for text in ["Second point", "Third point with more words to wrap around the placeholder width"]:
        frame.add_paragraph().text = text
    return deck


def deck_multi():
    deck = new()
    for index in range(5):
        slide = blank(deck)
        box(slide, 1, 1, 10, 2, f"Slide number {index + 1}", 44, font="Calibri")
        autoshape(slide, MSO_SHAPE.RECTANGLE, 1 + index, 3.5, 2, 2, fill=(50 * index, 100, 200 - 30 * index))
    return deck


def deck_shape_text():
    deck = new()
    slide = blank(deck)
    for index, kind in enumerate([MSO_SHAPE.RECTANGLE, MSO_SHAPE.OVAL, MSO_SHAPE.ROUNDED_RECTANGLE]):
        shape = autoshape(slide, kind, 0.8 + index * 4.2, 1.5, 3.8, 2.2, fill=(220, 230, 245), line=(40, 70, 120), line_width=2)
        shape.text_frame.text = f"Text inside shape {index}"
        shape.text_frame.paragraphs[0].runs[0].font.color.rgb = RGBColor(0, 0, 0)
        shape.text_frame.paragraphs[0].runs[0].font.size = Pt(24)
    return deck


def deck_small_slide():
    deck = Presentation()
    deck.slide_width = Inches(10)
    deck.slide_height = Inches(5.625)
    slide = blank(deck)
    box(slide, 0.5, 0.5, 9, 1, "Sixteen by nine at ten inches", 32, font="Calibri")
    autoshape(slide, MSO_SHAPE.STAR_5_POINT, 4, 2.2, 2, 2, fill=(255, 192, 0), line=(0, 0, 0))
    return deck


def deck_long_word():
    deck = new()
    slide = blank(deck)
    box(slide, 1, 1, 3, 3, "Supercalifragilisticexpialidocious_and_a_very_long_unbroken_token", 20, font="Calibri")
    return deck


def deck_dense():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 0.5, 0.4, 12.3, 6.8, "Dense paragraph one. " * 12, 14, font="Calibri")
    for index in range(5):
        add_paragraph(shape, f"Dense paragraph {index + 2}. " * 12, 14, font="Calibri")
    return deck


def deck_sub_super_font_size():
    deck = new()
    slide = blank(deck)
    shape = box(slide, 1, 1, 11, 3, "Mixed ", 24, font="Calibri")
    paragraph = shape.text_frame.paragraphs[0]
    for size, text in [(48, "LARGE "), (12, "small "), (30, "medium")]:
        run = paragraph.add_run()
        run.text = text
        run.font.size = Pt(size)
        run.font.name = "Calibri"
    return deck


BUILDERS = {
    "presets": deck_presets,
    "fills-and-strokes": deck_fills,
    "z-order": deck_overlap,
    "lines": deck_lines,
    "rotation": deck_rotation,
    "flips": deck_flips,
    "group": deck_group,
    "text-sizes": deck_text_sizes,
    "text-wrap": deck_text_wrap,
    "text-align": deck_text_align,
    "fonts": deck_fonts,
    "bold-italic": deck_bold_italic,
    "underline-colour": deck_underline_colour,
    "bullets": deck_bullets,
    "numbering": deck_numbering,
    "indents": deck_indents,
    "autofit-shrink": deck_autofit,
    "tabs": deck_tab,
    "table": deck_table,
    "table-wide": deck_table_wide,
    "picture-png": deck_picture_png,
    "picture-jpeg": deck_picture_jpeg,
    "picture-transform": deck_picture_transform,
    "rtl-arabic": deck_rtl_arabic,
    "rtl-hebrew": deck_rtl_hebrew,
    "rtl-mixed": deck_rtl_mixed,
    "rtl-bullets": deck_rtl_bullets,
    "unsupported-chart": deck_chart,
    "hidden-slide": deck_hidden,
    "layout-placeholders": deck_layouts,
    "multi-slide": deck_multi,
    "shape-text": deck_shape_text,
    "small-slide": deck_small_slide,
    "long-word": deck_long_word,
    "dense": deck_dense,
    "mixed-sizes": deck_sub_super_font_size,
}

for name, build in BUILDERS.items():
    save(build(), name)
for temporary in OUT.glob("_tmp_*"):
    temporary.unlink()
print(len(BUILDERS), "decks")
