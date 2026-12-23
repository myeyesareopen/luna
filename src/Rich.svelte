<script lang="ts">
  import { api } from './api';
  interface Props {
    text?: string;
  }

  let { text = '' }: Props = $props();
  const parts = (line: string) =>
    line.split(
      /(\[[^\]\n]+\]\(https?:\/\/[^)\s]+\)|https?:\/\/[^\s，。！？）)\]]+|\*\*[^*]+\*\*|`[^`]+`)/g,
    );
</script>

<div class="rich">
  {#each text.split('```') as chunk, i}{#if i % 2}<pre>{chunk.replace(
          /^[\w-]*\n/,
          '',
        )}</pre>{:else}{#each parts(chunk) as part}{#each [part.match(/^\[([^\]]+)\]\((https?:\/\/[^)]+)\)$/)] as link}{#if link || /^https?:/.test(part)}<button
              class="link"
              title={link?.[2] || part}
              onclick={() => api('link', { text: link?.[2] || part })}>{link?.[1] || part}</button
            >{:else if part.startsWith('**') && part.endsWith('**')}<b>{part.slice(2, -2)}</b
            >{:else if part.startsWith('`') && part.endsWith('`')}<code>{part.slice(1, -1)}</code
            >{:else}{part}{/if}{/each}{/each}{/if}{/each}
</div>
