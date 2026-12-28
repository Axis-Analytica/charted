/** Puts the keyboard in the agent's request box, once the pane that was opened is drawn. */
export const focusAgent = () => requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(".agent-input")?.focus()));

/** Whether the keyboard is in the Agent pane, where a view's own keys (Delete, Enter) are
 * not about what is selected in the view. */
export const inAgentPane = () => !!document.activeElement?.closest(".agent-pane");
