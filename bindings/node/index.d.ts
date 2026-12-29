export interface ExtractOptions {
  url?: string
  format?: 'markdown' | 'html' | 'text'
  links?: boolean
  images?: boolean /** false leaves out the heading that repeats the page title */
  title?: boolean /** > 0 keeps more, < 0 keeps less */
  recallBias?: number
}
export interface ExtractResult {
  content: string
  title?: string
  author?: string
  published?: string
  modified?: string
  description?: string
  site?: string
  image?: string
  url?: string
  language?: string
  type?: string
  confidence: number
  words: number
  warning?: 'challenge' | 'needs_js'
}
export function extract(html: string | Uint8Array, options?: ExtractOptions): ExtractResult
export function extractAsync(html: string | Uint8Array, options?: ExtractOptions): Promise<ExtractResult>
