-- from-word.lua: the reader half of `fb word format` (tools/fb/src/word.rs).
--
-- Pandoc reads the person's Word file (docx reader); this filter finds the "case details" table (a two-column table
-- whose first row is Field | Value, as `fb word starter` writes it), writes its rows to $FB_WORD_ROWS_OUT as JSON
-- ({"found": true, "rows": [[field, [line, ...]], ...]}) and leaves only the filing body: everything above the table,
-- the table itself and the "Write your filing below this line." marker are dropped. word.rs turns the rows into the
-- YAML frontmatter, using the doc type's sample frontmatter for the shape of each value.

local MARK_BODY = "write your filing below this line"
local BLANK = "(blank line)"

local function trim(s)
  return (s:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function lower(s)
  return pandoc.text.lower(trim(s))
end

-- the lines of one table cell: one per paragraph, list item or line break (Shift+Enter)
local function cell_lines(blocks)
  local out = {}
  local function push(s)
    s = trim(s)
    if lower(s) == BLANK then
      out[#out + 1] = ""
    elseif s ~= "" then
      out[#out + 1] = s
    end
  end
  local function inlines(ils)
    local cur = {}
    for _, il in ipairs(ils) do
      if il.t == "LineBreak" then
        push(pandoc.utils.stringify(cur))
        cur = {}
      else
        cur[#cur + 1] = il
      end
    end
    push(pandoc.utils.stringify(cur))
  end
  local function block(b)
    if b.t == "Para" or b.t == "Plain" then
      inlines(b.content)
    elseif b.t == "BulletList" or b.t == "OrderedList" then
      for _, item in ipairs(b.content) do
        for _, ib in ipairs(item) do
          block(ib)
        end
      end
    elseif b.t == "Div" or b.t == "BlockQuote" then
      for _, ib in ipairs(b.content) do
        block(ib)
      end
    else
      push(pandoc.utils.stringify(b))
    end
  end
  for _, b in ipairs(blocks) do
    block(b)
  end
  return out
end

local function row_cells(row)
  return row.cells
end

local function cell_text(c)
  return lower(pandoc.utils.stringify(c.contents))
end

local function is_field_value(row)
  local cells = row_cells(row)
  return #cells >= 2 and cell_text(cells[1]) == "field" and cell_text(cells[2]) == "value"
end

-- every row of the table, head first, as a flat list
local function all_rows(tbl)
  local rows = {}
  for _, r in ipairs(tbl.head.rows) do
    rows[#rows + 1] = r
  end
  for _, body in ipairs(tbl.bodies) do
    for _, r in ipairs(body.head) do
      rows[#rows + 1] = r
    end
    for _, r in ipairs(body.body) do
      rows[#rows + 1] = r
    end
  end
  return rows
end

local function details(tbl)
  local rows = all_rows(tbl)
  if #rows == 0 or not is_field_value(rows[1]) then
    return nil
  end
  local out = {}
  for i = 2, #rows do
    local cells = row_cells(rows[i])
    if #cells >= 2 then
      local key = trim(pandoc.utils.stringify(cells[1].contents))
      if key ~= "" then
        out[#out + 1] = { key, cell_lines(cells[2].contents) }
      end
    end
  end
  return out
end

local function write(path, text)
  local f = assert(io.open(path, "wb"), "from-word.lua: cannot write " .. tostring(path))
  f:write(text)
  f:close()
end

-- Word's curly quotes, kept as they are. The body is written with the court's reader extensions, `smart` among
-- them, which would write a curly quote as a straight one for the reader to curl again, and a quote that opens right
-- after a letter (a“stand”) would come back closing. Raw markdown is written as it is.
local CURLY = { ["\u{2018}"] = true, ["\u{2019}"] = true, ["\u{201C}"] = true, ["\u{201D}"] = true }

local function keep_quotes(s)
  local text = s.text
  local has = false
  for _, c in utf8.codes(text) do
    if CURLY[utf8.char(c)] then
      has = true
      break
    end
  end
  if not has then
    return nil
  end
  local out, cur = {}, {}
  for _, c in utf8.codes(text) do
    local ch = utf8.char(c)
    if CURLY[ch] then
      if #cur > 0 then
        out[#out + 1] = pandoc.Str(table.concat(cur))
        cur = {}
      end
      out[#out + 1] = pandoc.RawInline(FORMAT:match("^commonmark") and "commonmark" or FORMAT, ch)
    else
      cur[#cur + 1] = ch
    end
  end
  if #cur > 0 then
    out[#out + 1] = pandoc.Str(table.concat(cur))
  end
  return out
end

-- a paragraph with nothing in it but spaces (no-break ones too): Word's spacer paragraphs, which a court's template
-- spaces for itself
local function empty(b)
  if b.t ~= "Para" and b.t ~= "Plain" then
    return false
  end
  local only_text = true
  b:walk({ Inline = function(il)
    if il.t ~= "Str" and il.t ~= "Space" and il.t ~= "SoftBreak" and il.t ~= "LineBreak" then
      only_text = false
    end
  end })
  return only_text and trim((pandoc.utils.stringify(b):gsub("\u{00A0}", " "))) == ""
end

-- a template marker that starter.lua wrote out as text (<!--signature-->, <!--unnumbered-->), back to the raw
-- marker the court's template reads
local function markers(s)
  local text = s.text
  if not text:find("<!%-%-[%w%-]+%-%->") then
    return nil
  end
  local fmt = FORMAT:match("^commonmark") and "commonmark" or FORMAT
  local out, pos = {}, 1
  for a, m, b in text:gmatch("()(<!%-%-[%w%-]+%-%->)()") do
    if a > pos then
      out[#out + 1] = pandoc.Str(text:sub(pos, a - 1))
    end
    out[#out + 1] = pandoc.RawInline(fmt, m)
    pos = b
  end
  if pos <= #text then
    out[#out + 1] = pandoc.Str(text:sub(pos))
  end
  return out
end

function Pandoc(doc)
  local found, rows, start = false, {}, 1
  for i, b in ipairs(doc.blocks) do
    if b.t == "Table" then
      local d = details(b)
      if d then
        found, rows, start = true, d, i + 1
        break
      end
    end
  end
  local out = os.getenv("FB_WORD_ROWS_OUT")
  if out then
    write(out, pandoc.json.encode({ found = found, rows = rows }))
  end
  if not found then
    return doc
  end
  local body = pandoc.Blocks({})
  local skipping = true
  for i = start, #doc.blocks do
    local b = doc.blocks[i]
    if skipping and empty(b) then
      -- leading empty paragraphs
    elseif skipping and lower(pandoc.utils.stringify(b)):sub(1, #MARK_BODY) == MARK_BODY then
      skipping = false
    else
      skipping = false
      if not empty(b) then
        body:insert(b)
      end
    end
  end
  return pandoc.Pandoc(body, pandoc.Meta({})):walk({ Str = markers }):walk({ Str = keep_quotes })
end
