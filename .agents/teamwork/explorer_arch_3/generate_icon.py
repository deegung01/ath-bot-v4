import os
from PIL import Image, ImageDraw, ImageFont

def create_ath_icon(filepath):
    size = (256, 256)
    # 32-bit RGBA
    img = Image.new("RGBA", size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # 1. Background Rounded Rectangle / Modern App Squircle
    # Slate dark background with subtle neon gradient
    margin = 8
    draw.rounded_rectangle(
        [(margin, margin), (256 - margin, 256 - margin)],
        radius=48,
        fill=(15, 23, 42, 255),  # Deep slate #0F172A
        outline=(16, 185, 129, 255),  # Emerald neon glow #10B981
        width=5
    )

    # Inner subtle border
    draw.rounded_rectangle(
        [(margin + 6, margin + 6), (256 - margin - 6, 256 - margin - 6)],
        radius=42,
        outline=(56, 189, 248, 120),  # Cyan glow
        width=2
    )

    # 2. Candlestick Bars in the background (Trading concept)
    # Candle 1 (left)
    draw.line([(60, 130), (60, 190)], fill=(71, 85, 105, 180), width=3)
    draw.rectangle([(52, 145), (68, 175)], fill=(34, 197, 94, 200)) # Green

    # Candle 2 (mid-left)
    draw.line([(95, 110), (95, 180)], fill=(71, 85, 105, 180), width=3)
    draw.rectangle([(87, 125), (103, 160)], fill=(34, 197, 94, 220)) # Green

    # Candle 3 (mid-right)
    draw.line([(135, 90), (135, 160)], fill=(71, 85, 105, 180), width=3)
    draw.rectangle([(127, 105), (143, 140)], fill=(34, 197, 94, 240)) # Green

    # 3. Dynamic Surge Lightning / ATH Breakout Arrow
    # Rising diagonal arrow bursting through ceiling
    arrow_pts = [
        (45, 185),
        (100, 140),
        (140, 150),
        (205, 65),
    ]
    # Draw glowing trail
    for w, a in [(12, 40), (8, 90), (5, 220), (3, 255)]:
        draw.line(arrow_pts, fill=(56, 189, 248, a), width=w, joint="curve")
        draw.line(arrow_pts, fill=(16, 185, 129, a), width=max(1, w - 2), joint="curve")

    # Arrowhead
    draw.polygon([(205, 50), (170, 75), (195, 95)], fill=(56, 189, 248, 255))
    draw.polygon([(202, 55), (175, 75), (193, 90)], fill=(255, 255, 255, 255))

    # 4. Bold Modern "ATH" typography at bottom
    # Use built-in or default font drawing
    # Fallback to bold polygons/lines for crisp resolution-independent typography if ttf not found
    # Let's draw "ATH" with geometric primitives for 100% crispness:
    # Letter 'A' (x: 55 to 95, y: 195 to 235)
    draw.polygon([(75, 195), (85, 195), (100, 235), (88, 235), (83, 220), (67, 220), (62, 235), (50, 235)], fill=(241, 245, 249, 255))
    draw.polygon([(75, 205), (71, 214), (79, 214)], fill=(15, 23, 42, 255))

    # Letter 'T' (x: 105 to 145, y: 195 to 235)
    draw.rectangle([(105, 195), (145, 205)], fill=(56, 189, 248, 255))
    draw.rectangle([(120, 205), (130, 235)], fill=(56, 189, 248, 255))

    # Letter 'H' (x: 155 to 195, y: 195 to 235)
    draw.rectangle([(155, 195), (167, 235)], fill=(16, 185, 129, 255))
    draw.rectangle([(183, 195), (195, 235)], fill=(16, 185, 129, 255))
    draw.rectangle([(167, 210), (183, 220)], fill=(16, 185, 129, 255))

    # Save as PNG
    png_path = filepath.replace(".ico", ".png")
    img.save(png_path, "PNG")
    print(f"Saved PNG to {png_path}")

    # Save as multi-resolution ICO (256, 128, 64, 48, 32, 16)
    sizes = [(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (16, 16)]
    img.save(filepath, format="ICO", sizes=sizes)
    print(f"Saved multi-resolution ICO to {filepath}")

if __name__ == "__main__":
    out_dir = r"C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3"
    ico_path = os.path.join(out_dir, "ath_bot.ico")
    create_ath_icon(ico_path)
