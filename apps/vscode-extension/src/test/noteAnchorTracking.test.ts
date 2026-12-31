import * as assert from 'node:assert';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import * as path from 'node:path';

import { suite, test } from 'mocha';
import * as vscode from 'vscode';

import { CliClient } from '../core/cliClient';
import { CurrentFileNotesStore } from '../features/current-file/store';
import type { InlineNoteDraft } from '../features/inline-editor/draft';
import { InlineNoteEditor } from '../features/inline-editor/editor';
import { InlineNoteEditorService } from '../features/inline-editor/service';
import type { NoteView } from '../types';
import { readLineContext, readSymbolSignature, symbolDeclarationLine } from '../utils/symbols';

suite('Note anchor tracking', () => {
  test('sends line context when adding a line note', async () => {
    const { client, calls } = createClient();

    await new InlineNoteEditorService(client).saveDraft({
      mode: 'create',
      workspaceRoot: '/workspace',
      sourceFile: 'a.ts',
      kind: 'Line',
      anchorSummary: 'Line 2:1',
      line: 2,
      column: 1,
      lineContext: { text: '- target', after: 'next' },
      content: 'note',
      tagsText: '',
    });

    const args = calls[0] ?? [];
    assert.strictEqual(args[args.indexOf('--line-text') + 1], '- target');
    assert.strictEqual(args[args.indexOf('--line-after') + 1], 'next');
    assert.ok(!args.includes('--line-before'));
  });

  test('lists notes against unsaved text through stdin', async () => {
    const { client, calls, inputs } = createClient();

    await client.listNotes('/workspace', 'a.ts', 'unsaved 메모\n');
    await client.listNotes('/workspace', 'a.ts');

    assert.deepStrictEqual(inputs, ['unsaved 메모\n']);
    assert.ok(calls[0]?.includes('--source-stdin'));
    assert.ok(!calls[1]?.includes('--source-stdin'));
  });

  test('reports the CLI error when listing unsaved text fails', async () => {
    const { client } = createClient('vault is unreadable');

    await assert.rejects(client.listNotes('/workspace', 'a.ts', 'text'), /vault is unreadable/);
  });

  test('reads the nearest non-blank neighbours and skips very long lines', async () => {
    const document = await vscode.workspace.openTextDocument({
      content: `first\n\n  target\n\nlast\n${'x'.repeat(5000)}`,
    });

    assert.deepStrictEqual(readLineContext(document, 2), {
      text: 'target', before: 'first', after: 'last',
    });
    assert.strictEqual(readLineContext(document, 5), undefined);
    assert.strictEqual(readLineContext(document, 99), undefined);
  });

  test('uses the line that names a symbol instead of its doc comment', async () => {
    const document = await vscode.workspace.openTextDocument({
      content: '/// Docs.\n#[inline]\nfn target() {\n}\n',
    });
    const symbol = new vscode.DocumentSymbol(
      'target', '', vscode.SymbolKind.Function,
      new vscode.Range(0, 0, 3, 1), new vscode.Range(2, 3, 2, 9),
    );

    assert.strictEqual(symbolDeclarationLine(symbol), 2);
    assert.strictEqual(readSymbolSignature(document, symbol), 'fn target() {');
  });

  test('uses the unsaved buffer to display notes and to create one', async () => {
    const root = await mkdtemp(path.join(tmpdir(), 'frilvault-buffer-'));
    const file = path.join(root, 'a.txt');
    await writeFile(file, 'one\ntwo\n');

    try {
      const document = await vscode.workspace.openTextDocument(file);
      const textEditor = await vscode.window.showTextDocument(document);
      await textEditor.edit((edit) => edit.insert(new vscode.Position(0, 0), 'new\n'));
      textEditor.selection = new vscode.Selection(1, 0, 1, 0);

      const texts: Array<string | undefined> = [];
      const client = {
        listNotes: async (_root: string, _file: string, text?: string) => {
          texts.push(text);
          return [];
        },
        tagList: async () => [],
      } as unknown as CliClient;
      const store = new CurrentFileNotesStore(client, () => true, () => root);
      const { editor, opened } = createEditor(client, root);

      try {
        await store.syncActiveEditor(textEditor);
        await editor.openCreateHere(textEditor, 'Line');
      } finally {
        store.dispose();
        editor.dispose();
      }

      assert.deepStrictEqual(texts, ['new\none\ntwo\n', 'new\none\ntwo\n']);
      assert.deepStrictEqual(opened[0]?.lineContext, {
        text: 'one', before: 'new', after: 'two',
      });
    } finally {
      await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
      await rm(root, { recursive: true, force: true });
    }
  });

  test('opens the existing note after a symbol signature was edited', async () => {
    const existing: NoteView = {
      source_file: 'a.ts',
      note: {
        id: 'existing',
        content: 'kept',
        anchor: { type: 'Symbol', name: 'load', kind: 'Function', signature: 'function load() {' },
      },
      resolved: { line: 4, column: 1 },
    };
    const client = {
      listNotes: async () => [existing],
      tagList: async () => [],
    } as unknown as CliClient;
    const { editor, opened } = createEditor(client, '/tmp/workspace');

    try {
      await editor.openCreateOrEditAt('a.ts', {
        type: 'Symbol',
        name: 'load',
        kind: 'function',
        signature: 'function load(id: number) {',
        line_hint: 4,
      });
    } finally {
      editor.dispose();
    }

    assert.strictEqual(opened[0]?.noteId, 'existing');
  });
});

function createClient(failure?: string) {
  const calls: string[][] = [];
  const inputs: string[] = [];
  const respond = async (args: string[]) => {
    if (args[0] === '--version') {
      return { stdout: 'flvt 0.1.0', stderr: '' };
    }
    calls.push(args);
    if (failure) {
      throw Object.assign(new Error('exit 1'), { stderr: failure });
    }
    return { stdout: '[]', stderr: '' };
  };
  const client = new CliClient({
    getConfiguredCliPath: () => '/custom/flvt',
    extensionVersion: '0.1.0',
    existsSync: () => true,
    access: async () => undefined,
    execFile: async (_file, args) => respond(args),
    spawnWithInput: async (_file, args, options) => {
      inputs.push(options.input);
      return respond(args);
    },
  });
  return { client, calls, inputs };
}

function createEditor(cliClient: CliClient, workspaceRoot: string) {
  const opened: InlineNoteDraft[] = [];
  const editor = new InlineNoteEditor({
    cliClient,
    getWorkspaceRoot: () => workspaceRoot,
    refreshNoteState: async () => undefined,
    panel: {
      open: (_context, draft) => opened.push(draft),
      updateDraft: () => undefined,
      close: () => undefined,
      isOpen: () => opened.length > 0,
    },
  });
  editor.register({
    subscriptions: [],
    workspaceState: { get: () => undefined, update: async () => undefined },
  } as unknown as vscode.ExtensionContext);
  return { editor, opened };
}
