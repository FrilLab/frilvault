import * as vscode from 'vscode';

import type { LineContext } from '../types';

/**
 * Finds the innermost document symbol at a cursor position.
 *
 * Used when creating symbol notes from the active editor context.
 *
 * 커서 위치의 가장 안쪽 document symbol을 찾습니다.
 *
 * 활성 editor context에서 symbol note를 만들 때 사용합니다.
 */
export async function findSymbolAtPosition(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.DocumentSymbol | undefined> {
  const symbols = await vscode.commands.executeCommand<
    vscode.DocumentSymbol[] | undefined
  >('vscode.executeDocumentSymbolProvider', document.uri);

  if (!symbols || symbols.length === 0) {
    return undefined;
  }

  return findInnermostSymbol(symbols, position);
}

/** Finds a symbol only when the position is within its declaration name. */
export async function findSymbolDeclarationAtPosition(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.DocumentSymbol | undefined> {
  const symbols = await vscode.commands.executeCommand<
    vscode.DocumentSymbol[] | undefined
  >('vscode.executeDocumentSymbolProvider', document.uri);

  if (!symbols || symbols.length === 0) {
    return undefined;
  }

  return findInnermostSymbolDeclaration(symbols, position);
}

/**
 * Resolves a symbol anchor for note creation at a cursor position.
 *
 * Blank or whitespace-only lines prefer a line anchor even when the cursor is
 * inside a symbol range. Non-blank lines inside a symbol still use a symbol
 * anchor.
 *
 * 커서 위치에서 note 생성용 symbol anchor를 결정합니다.
 *
 * 공백/빈 줄은 symbol range 안이어도 line anchor를 사용하고, symbol 내부의
 * 실제 코드 줄은 symbol anchor를 사용합니다.
 */
export async function findSymbolAnchorAtPosition(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.DocumentSymbol | undefined> {
  if (isBlankLineAtPosition(document, position)) {
    return undefined;
  }

  return findSymbolAtPosition(document, position);
}

export function isBlankLineAtPosition(
  document: vscode.TextDocument,
  position: vscode.Position,
): boolean {
  return document.lineAt(position.line).text.trim().length === 0;
}

function findInnermostSymbol(
  symbols: readonly vscode.DocumentSymbol[],
  position: vscode.Position,
): vscode.DocumentSymbol | undefined {
  for (const symbol of symbols) {
    if (!symbol.range.contains(position)) {
      continue;
    }

    const nested = findInnermostSymbol(symbol.children, position);
    return nested ?? symbol;
  }

  return undefined;
}

function findInnermostSymbolDeclaration(
  symbols: readonly vscode.DocumentSymbol[],
  position: vscode.Position,
): vscode.DocumentSymbol | undefined {
  for (const symbol of symbols) {
    const nested = findInnermostSymbolDeclaration(symbol.children, position);
    if (nested) {
      return nested;
    }

    if (symbol.selectionRange.contains(position)) {
      return symbol;
    }
  }

  return undefined;
}

export function mapDocumentSymbolKind(kind: vscode.SymbolKind): string {
  switch (kind) {
    case vscode.SymbolKind.Function:
      return 'function';
    case vscode.SymbolKind.Method:
      return 'method';
    case vscode.SymbolKind.Class:
    case vscode.SymbolKind.Struct:
      return 'struct';
    case vscode.SymbolKind.Enum:
      return 'enum';
    case vscode.SymbolKind.Interface:
      return 'trait';
    default:
      return 'unknown';
  }
}

export function readSymbolSignature(
  document: vscode.TextDocument,
  symbol: vscode.DocumentSymbol,
): string | undefined {
  const line = document.lineAt(symbolDeclarationLine(symbol)).text.trim();
  return line.length > 0 ? line : undefined;
}

/**
 * Zero-based line that names the symbol.
 *
 * `range` can start earlier, at a doc comment, attribute, or decorator.
 */
export function symbolDeclarationLine(symbol: vscode.DocumentSymbol): number {
  return symbol.selectionRange.start.line;
}

/** Longer lines are generated code, and would not fit in a command line. */
const MAX_CONTEXT_LINE_LENGTH = 2000;

/** Reads the text that lets a line note follow its code, or `undefined` for very long lines. */
export function readLineContext(
  document: vscode.TextDocument,
  line: number,
): LineContext | undefined {
  if (line < 0 || line >= document.lineCount) {
    return undefined;
  }

  const nearest = (step: 1 | -1): string | undefined => {
    for (let index = line + step; index >= 0 && index < document.lineCount; index += step) {
      const text = document.lineAt(index).text.trim();
      if (text.length > 0) {
        return text;
      }
    }
    return undefined;
  };
  const context = {
    text: document.lineAt(line).text.trim(),
    before: nearest(-1),
    after: nearest(1),
  };

  return [context.text, context.before, context.after]
    .some((text) => (text?.length ?? 0) > MAX_CONTEXT_LINE_LENGTH)
    ? undefined
    : context;
}
