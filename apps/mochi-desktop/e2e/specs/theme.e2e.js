// Appearance (owner request 2026-12-23), on the real app: Dark changes the window's colours at
// once, is still on after the page loads again, and Light changes them back.
import { $, expect } from "@wdio/globals";
import { openTool } from "./_ui.js";

const select = () => $('[data-testid="theme-select"]');
/** The page's background as [r, g, b]. */
const background = () =>
  browser.execute(() => getComputedStyle(document.body).backgroundColor.match(/\d+/g).slice(0, 3).map(Number));
const isDark = async () => Math.max(...(await background())) < 80;

describe("appearance", () => {
  after(async () => {
    await select().selectByAttribute("value", "system");
  });

  it("Dark applies at once and survives a reload; Light goes back", async () => {
    await select().waitForDisplayed();
    await expect(select()).toHaveValue("system");
    await select().selectByAttribute("value", "dark");
    await browser.waitUntil(isDark, { timeoutMsg: "the window did not turn dark" });

    await browser.refresh();
    await openTool("start-settings");
    await $('[data-testid="settings-tab-general"]').click();
    await select().waitForDisplayed();
    await expect(select()).toHaveValue("dark");
    expect(await isDark()).toBe(true);

    await select().selectByAttribute("value", "light");
    await browser.waitUntil(async () => !(await isDark()), { timeoutMsg: "the window did not turn light" });
  });
});
