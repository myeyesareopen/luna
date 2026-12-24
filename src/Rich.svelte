<script lang="ts">
  import { tr } from './i18n.svelte';
  import { api } from './api';
  import { richBlocks } from './richText';
  import ChartView from './ChartView.svelte';
  interface Props {
    text?: string;
    streaming?: boolean;
  }

  let { text = '', streaming = false }: Props = $props();
  const blocks = $derived(richBlocks(text, streaming));
  const parts = (line: string) =>
    line
      .split(
        /(\[[^\]\n]+\]\(https?:\/\/[^)\s]+\)|https?:\/\/[^\s，。！？）)\]]+|\*\*[^*]+\*\*|`[^`]+`)/g,
      )
      .filter(Boolean)
      .map((part) => {
        const link = part.match(/^\[([^\]]+)\]\((https?:\/\/[^)]+)\)$/);
        return {
          part,
          href: link?.[2] ?? (/^https?:/.test(part) ? part : ''),
          label: link?.[1] ?? part,
        };
      });
</script>

{#snippet inline(value: string)}
  {#each parts(value) as { part, href, label }}
    {#if href}
      <button class="link" title={href} onclick={() => api('link', { text: href })}>{label}</button>
    {:else if part.startsWith('**') && part.endsWith('**')}
      <b>{part.slice(2, -2)}</b>
    {:else if part.startsWith('`') && part.endsWith('`')}
      <code>{part.slice(1, -1)}</code>
    {:else}{part}{/if}
  {/each}
{/snippet}

<div class="rich">
  {#each blocks as block}
    {#if block.kind === 'heading'}
      <svelte:element this={'h' + block.level} class="md-heading">
        {@render inline(block.text)}
      </svelte:element>
    {:else if block.kind === 'table'}
      <div class="table-scroll" role="region" aria-label={tr('表格')}>
        <table>
          <thead>
            <tr>
              {#each block.headers as header, col}
                <th scope="col" style:text-align={block.align[col]}>{@render inline(header)}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each block.rows as row}
              <tr>
                {#each row as cell, col}
                  <td style:text-align={block.align[col]}>{@render inline(cell)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if block.kind === 'chart'}
      {#key block.chart}
        <ChartView chart={block.chart} />
      {/key}
    {:else if block.kind === 'pending'}
      <div class="live">{tr('正在绘制图表…')}</div>
    {:else if block.kind === 'code'}
      <pre>{block.text}</pre>
    {:else}
      <p>
        {@render inline(
          block.text === '图表数据不完整或格式有误，无法绘制。' ? tr(block.text) : block.text,
        )}
      </p>
    {/if}
  {/each}
</div>
