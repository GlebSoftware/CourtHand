-- starter.lua: the Word starter of `fb word starter` (tools/fb/src/word.rs).
--
-- Reads a doc type's sample markdown and writes a Word file a person fills in: a short note, the "case details"
-- table (one row per frontmatter value, from $FB_WORD_ROWS: a JSON list of [field, [line, ...]]), a line that marks
-- where the filing starts, then the sample's body. `fb word format` reads the same table back (from-word.lua).

local MARK_BODY = "Write your filing below this line."
local BLANK = "(blank line)"

local function read_rows(path)
  local f = assert(io.open(path, "rb"), "starter.lua: cannot read " .. tostring(path))
  local text = f:read("a")
  f:close()
  return pandoc.json.decode(text, false)
end

local function plain(text)
  return pandoc.Plain(pandoc.Inlines(text))
end

local function cell(lines)
  local blocks = {}
  for _, line in ipairs(lines) do
    -- Word drops an empty paragraph on the way back (pandoc's docx reader), so a blank line is written out
    blocks[#blocks + 1] = pandoc.Para(pandoc.Inlines(line == "" and BLANK or line))
  end
  if #blocks == 0 then
    blocks[1] = pandoc.Para({})
  end
  return blocks
end

function Pandoc(doc)
  local rows = read_rows(os.getenv("FB_WORD_ROWS"))
  local title = os.getenv("FB_WORD_TITLE") or "Court filing"
  local body_rows = {}
  for _, r in ipairs(rows) do
    body_rows[#body_rows + 1] = { { plain(r[1]) }, cell(r[2]) }
  end
  local tbl = pandoc.utils.from_simple_table(pandoc.SimpleTable(
    {},
    { pandoc.AlignDefault, pandoc.AlignDefault },
    { 0.32, 0.68 },
    { { plain("Field") }, { plain("Value") } },
    body_rows
  ))
  local head = {
    pandoc.Para({ pandoc.Strong(pandoc.Inlines("CourtHand: " .. title)) }),
    pandoc.Para(pandoc.Inlines(
      "1. Fill in the table. Each row is one detail of the filing. Change only the Value column. "
      .. "Where a box holds several lines, put each one on its own line (press Enter). "
      .. "Empty a box to leave that detail out; type (blank line) for an empty line inside a box. CourtHand reads this table; it is not printed.")),
    pandoc.Para(pandoc.Inlines(
      "2. Replace the sample text below the line with your filing. Use Word's Heading styles for headings, "
      .. "Word footnotes for footnotes, and italics where you want italics. Do not type the caption, "
      .. "signature block, tables of contents or authorities, or certificates: CourtHand adds them.")),
    pandoc.Para(pandoc.Inlines(
      "3. Save, then run Format a Word document. Everything above the table is ignored.")),
    tbl,
    pandoc.Para({ pandoc.Strong(pandoc.Inlines(MARK_BODY)) }),
  }
  -- a template marker (an HTML comment such as <!--signature-->) has no place in Word: it is written as its own
  -- text, which from-word.lua reads back as the marker
  local function marker(text)
    return text:match("^%s*<!%-%-[%w%-]+%-%->%s*$") ~= nil
  end
  -- a marker the sample writes on the same line as its paragraph ("<!--unnumbered--> Text") goes at the start of
  -- that paragraph, since some templates read it from the paragraph's own line
  local source = ""
  local f = PANDOC_STATE.input_files[1] and io.open(PANDOC_STATE.input_files[1], "rb")
  if f then
    source = f:read("a")
    f:close()
  end
  local function same_line(text)
    local m = text:gsub("^%s+", ""):gsub("%s+$", "")
    local start = source:find(m, 1, true)
    while start do
      if source:sub(start + #m):match("^[ \t]+%S") then
        return true
      end
      start = source:find(m, start + 1, true)
    end
    return false
  end
  local body = doc.blocks:walk({
    Blocks = function(bs)
      local out = pandoc.Blocks({})
      local i = 1
      while i <= #bs do
        local b, nxt = bs[i], bs[i + 1]
        if b.t == "RawBlock" and b.format == "html" and marker(b.text) and nxt and nxt.t == "Para"
            and same_line(b.text) then
          local ils = pandoc.Inlines({ pandoc.Str((b.text:gsub("^%s+", ""):gsub("%s+$", ""))), pandoc.Space() })
          ils:extend(nxt.content)
          out:insert(pandoc.Para(ils))
          i = i + 2
        else
          out:insert(b)
          i = i + 1
        end
      end
      return out
    end,
  }):walk({
    RawInline = function(r)
      if r.format == "html" and marker(r.text) then
        return pandoc.Str(r.text)
      end
    end,
    RawBlock = function(r)
      if r.format == "html" and marker(r.text) then
        return pandoc.Para({ pandoc.Str((r.text:gsub("^%s+", ""):gsub("%s+$", ""))) })
      end
    end,
  })
  local blocks = pandoc.Blocks(head)
  blocks:extend(body)
  -- the sample's frontmatter is in the table; pandoc would print a title from it
  return pandoc.Pandoc(blocks, pandoc.Meta({}))
end
