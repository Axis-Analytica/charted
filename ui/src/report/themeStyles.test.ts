import { describe, expect, it } from "vitest";
import { prop, visualDef } from "./registry";
import { setStyleDefaults, styleDefaults, textTokens, themeDefault } from "./themeStyles";

const theme = {
  name: "Styled",
  dataColors: ["#123456"],
  textClasses: { title: { fontSize: 18, color: "#AA0000", fontFace: "Georgia" }, label: { fontSize: 10 }, callout: { fontSize: 40 } },
  visualStyles: {
    "*": {
      "*": {
        title: [{ show: false, alignment: "Center" }],
        legend: [{ show: true, position: "BottomCenter" }],
        labels: [{ show: true }],
        valueAxis: [{ gridlineShow: false, showAxisTitle: true }],
        border: [{ show: false, color: { solid: { color: "#112233" } }, radius: 6 }],
        background: [{ color: { solid: { color: "#445566" } }, transparency: 20 }],
        dataPoint: [{ defaultColor: { solid: { color: "#00FF00" } } }],
        // Not something charted formats: kept in the theme, ignored here.
        zoom: [{ show: true }],
      },
    },
    clusteredColumnChart: { "*": { title: [{ show: true, fontSize: 20 }] } },
    card: { "*": { labels: [{ fontSize: 50 }], categoryLabels: [{ show: false }] } },
    pieChart: { "*": { title: [{ fontSize: 99 }] } },
    lineChart: { "*": { lineStyles: [{ strokeWidth: 4, showMarker: true }], legend: [{ position: "LeftCenter" }] } },
  },
};

describe("a theme's visual styles as format defaults", () => {
  const d = styleDefaults(theme);

  it("maps Power BI objects and properties to charted's", () => {
    expect(themeDefault("lineChart", "title", "show", d)).toBe(false);
    expect(themeDefault("lineChart", "title", "align", d)).toBe("center");
    expect(themeDefault("lineChart", "legend", "position", d)).toBe("leftCenter");
    expect(themeDefault("lineChart", "dataLabels", "show", d)).toBe(true);
    expect(themeDefault("lineChart", "valueAxis", "gridlines", d)).toBe(false);
    expect(themeDefault("lineChart", "valueAxis", "title", d)).toBe(true);
    expect(themeDefault("lineChart", "background", "border", d)).toBe(false);
    expect(themeDefault("lineChart", "background", "borderColor", d)).toBe("#112233");
    expect(themeDefault("lineChart", "background", "radius", d)).toBe(6);
    expect(themeDefault("lineChart", "background", "color", d)).toBe("#445566");
    expect(themeDefault("lineChart", "background", "transparency", d)).toBe(20);
    expect(themeDefault("lineChart", "colors", "fill", d)).toBe("#00FF00");
    expect(themeDefault("lineChart", "lines", "width", d)).toBe(4);
    expect(themeDefault("lineChart", "lines", "markers", d)).toBe(true);
    expect(themeDefault("lineChart", "zoom", "show", d)).toBeUndefined();
  });

  it("reads text sizes as points, and the look of axes and the legend", () => {
    const axis = [{ fontSize: 9, labelColor: { solid: { color: "#112233" } }, gridlineColor: "#445566" }];
    const own = styleDefaults({ visualStyles: { "*": { "*": { valueAxis: axis, legend: [{ fontSize: 9, labelColor: "#112233", position: "TopRight" }] } } } });
    expect(own["*"]).toEqual({ valueAxis: { fontSize: 12, color: "#112233", gridlineColor: "#445566" }, legend: { fontSize: 12, color: "#112233", position: "topRight" } });
    expect(styleDefaults({ visualStyles: { "*": { "*": { legend: [{ position: "Middle", fontSize: "9" }] } } } })).toEqual({});
  });

  it("lets a visual type's styles override the wildcard, and those override text classes", () => {
    // clusteredColumnChart is charted's columnChart.
    expect(themeDefault("columnChart", "title", "show", d)).toBe(true);
    expect(themeDefault("columnChart", "title", "fontSize", d)).toBe(26.67);
    expect(themeDefault("barChart", "title", "fontSize", d)).toBe(24);
    expect(themeDefault("lineChart", "dataLabels", "fontSize", d)).toBe(13.33);
    expect(themeDefault("card", "callout", "fontSize", d)).toBe(66.67);
    expect(themeDefault("multiRowCard", "callout", "fontSize", d)).toBe(53.33);
    expect(themeDefault("card", "label", "show", d)).toBe(false);
  });

  it("comes between a visual's own formatting and the registry's defaults", () => {
    const def = visualDef("lineChart");
    setStyleDefaults(d);
    try {
      expect(prop(undefined, def, "title", "show")).toBe(false);
      expect(prop({ title: { show: true } }, def, "title", "show")).toBe(true);
      expect(prop(undefined, def, "legend", "position")).toBe("leftCenter");
      // 99 points are out of range, which falls back to the registry's default.
      expect(prop(undefined, visualDef("pieChart"), "title", "fontSize")).toBe(13);
      expect(prop(undefined, def, "categoryAxis", "show")).toBe(true);
    } finally {
      setStyleDefaults({});
    }
    expect(prop(undefined, def, "title", "show")).toBe(true);
  });

  it("styles titles and the page font from text classes", () => {
    expect(textTokens(theme)).toEqual({ "--report-title-fg": "#AA0000", "--report-title-font": 'Georgia, Gelasio, "charted Georgia", "Merriweather Variable", var(--font-ui, sans-serif)' });
    expect(styleDefaults(null)).toEqual({});
  });
});
