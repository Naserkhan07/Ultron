// The console shows the MCP page read only until a plugin unlocks it.
const host = window.QwenPaw;
const React = host.host.React;
host.route.wrap("qwenpaw-mcp", "core.mcp", (Page) => function McpPage() {
  return React.createElement(Page, { managementMounted: true, managementAvailable: true });
});
