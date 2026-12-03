import { Fragment } from 'react';
import { documentSpans } from './document-draft';
import type { DocumentBlock } from './document-draft';

function inline(text: string) {
  return documentSpans(text).map((span, index) => {
    if (span.kind === 'bold') return <strong key={index}>{span.text}</strong>;
    if (span.kind === 'code') return <code key={index}>{span.text}</code>;
    return <Fragment key={index}>{span.text}</Fragment>;
  });
}

export function DocumentBlocks({ blocks }: { blocks: DocumentBlock[] }) {
  return blocks.map((part, index) => {
    switch (part.kind) {
      case 'paragraph':
        return <p dir="auto" key={index}>{inline(part.text)}</p>;
      case 'heading': {
        const Heading = part.level === 2 ? 'h2' : 'h3';
        return <Heading dir="auto" key={index}>{inline(part.text)}</Heading>;
      }
      case 'list': {
        const items = part.items.map((item, position) => <li key={position} dir="auto">{inline(item)}</li>);
        return part.ordered ? <ol key={index} start={part.start}>{items}</ol> : <ul key={index}>{items}</ul>;
      }
      case 'table':
        return <table key={index}>
          <thead><tr>{part.headers.map((header, column) =>
            <th scope="col" key={column} className={'align-' + part.alignments[column]}>{inline(header)}</th>,
          )}</tr></thead>
          <tbody>{part.rows.map((row, rowIndex) => <tr key={rowIndex}>{row.map((cell, column) =>
            <td key={column} className={'align-' + part.alignments[column]}>{inline(cell)}</td>,
          )}</tr>)}</tbody>
        </table>;
    }
  });
}
