// Renders the SVGs that draw.py left in DIR at the sizes it lists, as PNGs,
// and the small ones as bare pixels too:
//     node render.js DIR
// It needs Playwright with a Chromium: the drawings use SVG filters, which
// few other tools draw.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

(async () => {
  const dir = process.argv[2];
  const sizes = JSON.parse(fs.readFileSync(path.join(dir, 'sizes.json'), 'utf8'));
  const browser = await chromium.launch();
  const page = await browser.newPage({ deviceScaleFactor: 1 });
  for (const [name, all] of Object.entries(sizes)) {
    const svg = fs.readFileSync(path.join(dir, `${name}.svg`), 'utf8');
    for (const size of all) {
      await page.setViewportSize({ width: size, height: size });
      await page.setContent(
        `<style>body{margin:0}svg{display:block;width:${size}px;height:${size}px}</style>${svg}`);
      const png = await page.screenshot({ omitBackground: true });
      fs.writeFileSync(path.join(dir, `${name}-${size}.png`), png);
      if (size > 128) continue;
      const pixels = await page.evaluate(async (url) => {
        const image = new Image();
        image.src = url;
        await image.decode();
        const canvas = document.createElement('canvas');
        [canvas.width, canvas.height] = [image.width, image.height];
        const c = canvas.getContext('2d');
        c.drawImage(image, 0, 0);
        return Array.from(c.getImageData(0, 0, image.width, image.height).data);
      }, `data:image/png;base64,${png.toString('base64')}`);
      fs.writeFileSync(path.join(dir, `${name}-${size}.rgba`), Buffer.from(pixels));
    }
  }
  await browser.close();
})();
