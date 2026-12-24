<script lang="ts">
  import { tr } from './i18n.svelte';
  import { api } from './api';
  import { FolderOpen } from 'lucide-svelte';
  import { inlineParts, richBlocks } from './richText';
  import ChartView from './ChartView.svelte';
  interface Props {
    text?: string;
    streaming?: boolean;
    onLinkError: (error: unknown) => void;
  }

  let { text = '', streaming = false, onLinkError }: Props = $props();
  const blocks = $derived(richBlocks(text, streaming));
  function openLink(op: 'link' | 'file' | 'reveal', text: string) {
    void api(op, { text }).catch(onLinkError);
  }
</script>

{#snippet inline(value: string)}
  {#each inlineParts(value) as part}
    {#if part.kind === 'file'}
      <span class="file-link">
        <button class="link" title={part.href} onclick={() => openLink('file', part.href)}
          >{part.text}</button
        >
        <button
          class="reveal-file"
          title={tr('在文件夹中显示')}
          aria-label={tr('在文件夹中显示') + ' · ' + part.text}
          onclick={() => openLink('reveal', part.href)}><FolderOpen size={15} /></button
        >
      </span>
    {:else if part.kind === 'link'}
      <button class="link" title={part.href} onclick={() => openLink('link', part.href)}
        >{part.text}</button
      >
    {:else if part.kind === 'bold'}
      <b>{@render inline(part.text)}</b>
    {:else if part.kind === 'code'}
      <code>{part.text}</code>
    {:else}{part.text}{/if}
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
