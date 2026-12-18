/* Run from the project root using Node and playwright-core with Chrome installed. */
const fs = require("node:fs");
const { chromium } = require("playwright-core");
(async () => {
  const svg = fs
    .readFileSync("ui/app.js", "utf8")
    .match(/const brand\s*=\s*\x60(.*?)\x60;/s)[1]
    .replace("<svg ", '<svg xmlns="http://www.w3.org/2000/svg" ');
  const browser = await chromium.launch({ channel: "chrome", headless: true });
  try {
    const page = await browser.newPage();
    const sizes = [16, 24, 32, 48, 64, 128, 256];
    const header = Buffer.alloc(6 + 16 * sizes.length);
    header.writeUInt16LE(1, 2);
    header.writeUInt16LE(sizes.length, 4);
    const icons = [];
    let offset = header.length;
    for (const [i, size] of sizes.entries()) {
      await page.setViewportSize({ width: size, height: size });
      await page.setContent("<style>body{margin:0}svg{display:block;width:100%}</style>" + svg);
      const image = await page.screenshot({ omitBackground: true });
      const base = 6 + 16 * i;
      header[base] = header[base + 1] = size % 256;
      header.writeUInt16LE(1, base + 4);
      header.writeUInt16LE(32, base + 6);
      header.writeUInt32LE(image.length, base + 8);
      header.writeUInt32LE(offset, base + 12);
      offset += image.length;
      icons.push(image);
    }
    fs.writeFileSync("ui/dirizher.ico", Buffer.concat([header, ...icons]));
  } finally {
    await browser.close();
  }
})();
