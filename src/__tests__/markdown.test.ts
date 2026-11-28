import React from 'react';
import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { MarkdownRenderer } from '../components/MarkdownRenderer';

describe('MarkdownRenderer XSS & KaTeX safety', () => {
  it('strips <script> tags, onerror attributes, and javascript: links', () => {
    const payload = [
      '<script>alert("xss")</script>',
      '<img src="x" onerror="alert(1)" />',
      '[click me](javascript:alert(2))',
      'Safe text remains.',
    ].join('\n\n');

    const { container } = render(React.createElement(MarkdownRenderer, { content: payload }));
    expect(container.querySelector('script')).toBeNull();
    expect(container.innerHTML).not.toContain('onerror');
    const links = Array.from(container.querySelectorAll('a'));
    for (const a of links) {
      const href = a.getAttribute('href') ?? '';
      expect(href.toLowerCase().startsWith('javascript:')).toBe(false);
    }
    expect(container.textContent).toContain('Safe text remains.');
  });

  it('blocks \\href{javascript:...} in KaTeX with trust: false', () => {
    const payload = '$\\href{javascript:alert(1)}{click}$';
    const { container } = render(React.createElement(MarkdownRenderer, { content: payload }));
    const links = Array.from(container.querySelectorAll('a'));
    for (const a of links) {
      const href = a.getAttribute('href') ?? '';
      expect(href.toLowerCase().startsWith('javascript:')).toBe(false);
    }
  });

  it('does not render navigable <a href="https://..."> links in WebView', () => {
    const payload = '[click](https://evil.example)';
    const { container } = render(React.createElement(MarkdownRenderer, { content: payload }));
    const navigable = container.querySelector('a[href^="http"]');
    expect(navigable).toBeNull();
    expect(container.textContent).toContain('click');
  });

  it('renders inline math $E = mc^2$ and fenced code blocks cleanly', () => {
    const payload = 'Energy is $E = mc^2$.\n\n```ts\nconst x = 42;\n```';
    const { container } = render(React.createElement(MarkdownRenderer, { content: payload }));
    expect(container.querySelector('.katex')).not.toBeNull();
    const code = container.querySelector('pre code');
    expect(code).not.toBeNull();
    expect(code?.textContent).toContain('const x = 42;');
  });
});
