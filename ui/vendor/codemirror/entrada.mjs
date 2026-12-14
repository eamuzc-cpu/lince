// Lo que el editor del teléfono usa de CodeMirror 6. `codemirror.mjs` sale de aquí (versiones en LICENSE-codemirror):
//   esbuild entrada.mjs --bundle --format=esm --minify --target=es2022 --outfile=codemirror.mjs
export {EditorState, EditorSelection, Compartment} from '@codemirror/state';
export {EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection} from '@codemirror/view';
export {history, undo, redo, defaultKeymap, historyKeymap, indentMore, indentWithTab, cursorCharLeft, cursorCharRight} from '@codemirror/commands';
export {HighlightStyle, syntaxHighlighting, bracketMatching, indentUnit} from '@codemirror/language';
export {closeBrackets, closeBracketsKeymap, insertBracket} from '@codemirror/autocomplete';
export {unifiedMergeView, getChunks} from '@codemirror/merge';
export {tags} from '@lezer/highlight';
export {javascript} from '@codemirror/lang-javascript';
export {python} from '@codemirror/lang-python';
export {rust} from '@codemirror/lang-rust';
export {html} from '@codemirror/lang-html';
export {css} from '@codemirror/lang-css';
export {json} from '@codemirror/lang-json';
export {markdown} from '@codemirror/lang-markdown';