-- blank.lua: the body of a CourtHand Word template (`fb word template`, tools/fb/src/wordlib.rs).
--
-- Reads a doc type's sample markdown and keeps only its shape, so the template carries no party's words: headings a
-- filing of this kind always has (INTRODUCTION, ARGUMENT, PRAYER FOR RELIEF, COUNT I, ..., the list below, and those
-- the samples of three courts or more share, $FB_BLANK_HEADINGS) stay as they are; any other heading becomes
-- "[Heading]" (the first one under each parent; later ones and what is under them are left out); the text between
-- two headings becomes one or two placeholder paragraphs. Template markers (an HTML comment block such as
-- <!-- notice --> or a paragraph that starts with one), a paragraph that is only a {{FIELD}} a court's filter fills,
-- and fenced divs stay where they are. The first list, block quotation and footnote the sample has are kept as one
-- placeholder each, so the template shows the court's style for them. $FB_BLANK_TOA, when set, is the one key of the
-- table of authorities wordlib.rs keeps: the first placeholder paragraph whose text cited an authority cites it, so a
-- template with a table of authorities has a row.

local TOA = os.getenv("FB_BLANK_TOA")
if TOA == "" then
  TOA = nil
end

-- headings a filing of a kind always has; compared after norm()
local GENERIC = {}
for _, h in ipairs({
  "ADDENDUM", "ANALYSIS", "APPENDIX", "ARGUMENT", "ARGUMENT AND AUTHORITIES", "ARGUMENT AND AUTHORITY",
  "ARGUMENTS AND AUTHORITIES", "ASSIGNMENTS OF ERROR", "BACKGROUND", "BACKGROUND FACTS",
  "BASIS FOR INVOKING JURISDICTION", "CAUSES OF ACTION", "CERTIFICATE OF COMPLIANCE", "CERTIFICATE OF SERVICE",
  "CERTIFICATE OF SERVICE AND COMPLIANCE", "CLAIMS FOR RELIEF", "CONCLUSION", "CONCLUSION AND PRAYER",
  "CONCLUSION AND RELIEF REQUESTED", "CONCLUSIONS OF LAW", "CONSTITUTIONAL AND STATUTORY PROVISIONS INVOLVED",
  "DEMAND FOR JURY TRIAL", "DISCUSSION", "FACTS", "FACTUAL ALLEGATIONS", "FACTUAL AND PROCEDURAL BACKGROUND",
  "FACTUAL BACKGROUND", "FINDINGS OF FACT", "GENERAL ALLEGATIONS", "GROUNDS FOR RELIEF", "INTEREST OF AMICI CURIAE",
  "INTEREST OF AMICUS CURIAE", "INTERESTS OF AMICI CURIAE", "INTRODUCTION", "INTRODUCTION AND SUMMARY OF ARGUMENT",
  "ISSUE PRESENTED", "ISSUE PRESENTED FOR REVIEW", "ISSUES PRESENTED", "ISSUES PRESENTED FOR REVIEW",
  "JURISDICTION", "JURISDICTION AND VENUE", "JURISDICTION & VENUE", "JURISDICTIONAL STATEMENT", "JURY DEMAND",
  "JURY TRIAL DEMAND", "LAW AND ARGUMENT", "LEGAL ARGUMENT", "LEGAL STANDARD", "LEGAL STANDARDS",
  "MEMORANDUM OF LAW", "MEMORANDUM OF POINTS AND AUTHORITIES", "NATURE AND STAGE OF THE PROCEEDINGS",
  "NATURE OF RELIEF SOUGHT", "NATURE OF THE ACTION", "NATURE OF THE CASE", "NOTICE OF MOTION", "OPINIONS BELOW",
  "ORDER", "PARTIES", "PARTIES, JURISDICTION AND VENUE", "PARTIES, JURISDICTION, AND VENUE", "PRAYER",
  "PRAYER FOR RELIEF", "PRELIMINARY STATEMENT", "PROCEDURAL BACKGROUND", "PROCEDURAL HISTORY", "PROCEEDINGS BELOW",
  "PROPOSITIONS OF LAW", "QUESTION PRESENTED", "QUESTIONS PRESENTED", "QUESTIONS PRESENTED FOR REVIEW",
  "REASONS FOR GRANTING THE PETITION", "RELEVANT BACKGROUND", "RELEVANT FACTS", "RELEVANT PROCEDURAL HISTORY",
  "RELIEF REQUESTED", "RELIEF SOUGHT", "REPLY", "REQUEST FOR ORAL ARGUMENT", "REQUEST FOR RELIEF", "REQUESTED RELIEF",
  "RESERVATION OF RIGHTS", "RESPONSE", "ROUTING STATEMENT", "STANDARD OF REVIEW", "STANDARDS OF REVIEW",
  "STATEMENT", "STATEMENT OF APPEALABILITY", "STATEMENT OF FACTS", "STATEMENT OF FACTS AND PROCEDURAL HISTORY",
  "STATEMENT OF INTEREST", "STATEMENT OF INTEREST OF AMICI CURIAE", "STATEMENT OF INTEREST OF AMICUS CURIAE",
  "STATEMENT OF ISSUES", "STATEMENT OF ISSUES PRESENTED", "STATEMENT OF JURISDICTION", "STATEMENT OF QUESTIONS INVOLVED",
  "STATEMENT OF RELATED CASES", "STATEMENT OF RELEVANT FACTS", "STATEMENT OF RELIEF SOUGHT",
  "STATEMENT OF STATUTORY JURISDICTION", "STATEMENT OF THE CASE", "STATEMENT OF THE CASE AND FACTS",
  "STATEMENT OF THE CASE AND OF THE FACTS", "STATEMENT OF THE FACTS", "STATEMENT OF THE FACTS AND CASE",
  "STATEMENT OF THE ISSUE", "STATEMENT OF THE ISSUES", "STATEMENT OF THE ISSUES PRESENTED FOR REVIEW",
  "STATEMENT OF UNDISPUTED FACTS", "STATEMENT REGARDING ORAL ARGUMENT",
  "STATEMENT REGARDING ORAL ARGUMENT AND DECISION", "SUMMARY", "SUMMARY OF ARGUMENT", "SUMMARY OF THE ARGUMENT",
  "THE PARTIES", "VENUE", "VERIFICATION", "GRANTED ISSUE", "GRANTED ISSUES", "ISSUES GRANTED",
  "NATURE AND STAGE OF PROCEEDINGS", "NATURE OF THE MOTION", "STATEMENT IN SUPPORT OF ORAL ARGUMENT",
  "COUNTER-STATEMENT OF ISSUES PRESENTED FOR REVIEW", "IDENTITIES OF PARTIES AND COUNSEL",
  "IDENTITY OF PARTIES AND COUNSEL", "MEMORANDUM",
}) do
  GENERIC[h] = true
end

local ORDINALS = "FIRST SECOND THIRD FOURTH FIFTH SIXTH SEVENTH EIGHTH NINTH TENTH ELEVENTH TWELFTH"

-- upper case, an enumeration ("I.", "A.", "1.", "(a)") and trailing punctuation off, spaces collapsed
local function norm(s)
  s = pandoc.text.upper(s)
  s = s:gsub("’", "'"):gsub("%s+", " "):gsub("^%s+", ""):gsub("%s+$", "")
  s = s:gsub("^%(?[IVXLC]+[.)]%s+", ""):gsub("^%(?[A-Z][.)]%s+", ""):gsub("^%(?%d+[.)]%s+", "")
  s = s:gsub("[.:;,]+$", "")
  return s
end

-- the headings the samples of three courts or more share ($FB_BLANK_HEADINGS, one a line; wordlib.rs)
local shared_path = os.getenv("FB_BLANK_HEADINGS")
local shared = shared_path and shared_path ~= "" and io.open(shared_path, "rb")
if shared then
  for line in shared:lines() do
    GENERIC[norm(line)] = true
  end
  shared:close()
end

local function generic(text)
  local n = norm(text)
  if GENERIC[n] then
    return true
  end
  -- "STANDARD OF REVIEW AND APPLICABLE LEGAL TEST": a generic heading joined to more words
  local first = n:match("^(.-) AND ")
  if first and GENERIC[first] then
    return true
  end
  -- COUNT I, COUNT 2, FIRST CLAIM FOR RELIEF, SECOND CAUSE OF ACTION (what follows a dash names the claim)
  local head = n:gsub("%s*[-–—:].*$", "")
  if head:match("^COUNT [IVXLC%d]+$") then
    return true, head
  end
  local ord, rest = head:match("^(%u+) (.+)$")
  if ord and ORDINALS:find(ord, 1, true) and (rest == "CLAIM FOR RELIEF" or rest == "CAUSE OF ACTION") then
    return true, head
  end
  return false
end

local function plain_text(text)
  return pandoc.Inlines(text)
end

local function is_marker_inline(il)
  return il.t == "RawInline" and il.format:match("html") and il.text:match("^%s*<!%-%-") ~= nil
end

local function is_marker_block(b)
  return b.t == "RawBlock" and b.format:match("html") and b.text:match("^%s*<!%-%-") ~= nil
end

local shown = { list = {}, quote = false, note = false }
local cited = false

-- what a run of body blocks between two headings had in it
local function new_group()
  return { paras = 0, toa = false, note = false, quote = false, lists = {} }
end

local function scan(blocks, g)
  for _, b in ipairs(blocks) do
    if b.t == "Para" or b.t == "Plain" or b.t == "LineBlock" then
      g.paras = g.paras + 1
    elseif b.t == "BlockQuote" then
      g.quote = true
    elseif b.t == "BulletList" or b.t == "OrderedList" then
      if not g.lists[b.t] then
        g.lists[b.t] = b
      end
      g.paras = g.paras + 1
    elseif b.t == "Table" then
      g.paras = g.paras + 1
    end
    if b.t ~= "Header" then
      b:walk({
        Link = function(l)
          if l.target:match("^toa:") then
            g.toa = true
          end
        end,
        Note = function()
          g.note = true
        end,
      })
    end
  end
end

local function placeholder_para(text, g, first)
  local inl = plain_text(text)
  if first and TOA and g.toa and not cited then
    cited = true
    inl:extend({ pandoc.Space(), pandoc.Str("See") , pandoc.Space() })
    inl:insert(pandoc.Link({ pandoc.Emph(plain_text("[Case name]")), pandoc.Str(","), pandoc.Space(),
      pandoc.Str("[citation]") }, "toa:" .. TOA))
    inl:insert(pandoc.Str("."))
  end
  if first and g.note and not shown.note then
    shown.note = true
    inl:insert(pandoc.Note({ pandoc.Para(plain_text("[Footnote text.]")) }))
  end
  return pandoc.Para(inl)
end

-- the placeholder blocks for one group of body text
local function emit(g, what, out)
  if g.paras == 0 and not g.quote then
    return
  end
  local text = what and "[Write this section here.]" or "[Write here.]"
  out:insert(placeholder_para(text, g, true))
  if g.quote and not shown.quote then
    shown.quote = true
    out:insert(pandoc.BlockQuote({ pandoc.Para(plain_text("[Quotation.]")) }))
  end
  for _, t in ipairs({ "OrderedList", "BulletList" }) do
    local l = g.lists[t]
    if l and not shown.list[t] then
      shown.list[t] = true
      local items = { { pandoc.Plain(plain_text("[First item.]")) }, { pandoc.Plain(plain_text("[Second item.]")) } }
      if t == "OrderedList" then
        out:insert(pandoc.OrderedList(items, l.listAttributes))
      else
        out:insert(pandoc.BulletList(items))
      end
    end
  end
  if g.paras > 1 then
    out:insert(pandoc.Para(plain_text("[Next paragraph.]")))
  end
end

-- the blank of one list of blocks (the body, or the content of a fenced div)
local function blank(blocks)
  local out = pandoc.Blocks({})
  local group, pending = new_group(), {}
  local what = nil -- set once the text is under a heading: its placeholder says "section"
  local dropping = nil -- the level of a left-out heading: its text and subheadings are left out too
  local used = {} -- level -> the parent heading's serial number that already has a "[Heading]" at that level
  local parent = { [0] = 0 }
  local serial = 0

  local function flush()
    if not dropping then
      scan(pending, group)
      emit(group, what, out)
    end
    group, pending = new_group(), {}
  end

  for _, b in ipairs(blocks) do
    if b.t == "Header" then
      flush()
      local lvl = b.level
      if dropping and lvl > dropping and not generic(pandoc.utils.stringify(b.content)) then
        goto continue
      end
      dropping = nil
      serial = serial + 1
      local text = pandoc.utils.stringify(b.content)
      local is_generic, label = generic(text)
      local up = parent[lvl - 1] or 0
      if is_generic then
        what = (label or norm(text))
        local lead = label and text:match("^(.-)%s*[-–—:]")
        if lead and lead ~= "" then
          -- "COUNT II: RECOVERY OF PAYMENTS TO ACME": the count stays, the claim is the case's own
          out:insert(pandoc.Header(lvl, plain_text(lead .. " – [Name of the claim]"), pandoc.Attr("", b.attr.classes, b.attr.attributes)))
        else
          out:insert(b)
        end
      elseif used[lvl] == up then
        dropping = lvl
        goto continue
      else
        used[lvl] = up
        what = "section"
        out:insert(pandoc.Header(lvl, plain_text(lvl == 1 and "[HEADING]" or "[Heading]"), pandoc.Attr("", b.attr.classes, b.attr.attributes)))
      end
      parent[lvl] = serial
      for l = lvl + 1, 9 do
        parent[l] = nil
      end
    elseif dropping then
      -- under a left-out heading
    elseif is_marker_block(b) then
      flush()
      -- an HTML block that starts with a marker and goes on with text ("<!--unnumbered--> WHEREFORE, Plaintiff ..."):
      -- the marker stays on the line, the text becomes a placeholder
      local markers = b.text:match("^(%s*<!%-%-.-%-%->)") or b.text
      local rest = b.text:sub(#markers + 1)
      while rest:match("^%s*<!%-%-.-%-%->") do
        local m = rest:match("^(%s*<!%-%-.-%-%->)")
        markers = markers .. m
        rest = rest:sub(#m + 1)
      end
      if rest:match("%S") then
        out:insert(pandoc.RawBlock(b.format, markers .. " " .. (what and "[Write this section here.]" or "[Write here.]")))
      else
        out:insert(b)
      end
    elseif (b.t == "Para" or b.t == "Plain") and #b.content > 0 and is_marker_inline(b.content[1]) then
      flush()
      local g = new_group()
      scan({ b }, g)
      local p = placeholder_para(what and "[Write this section here.]" or "[Write here.]", g, true)
      p.content:insert(1, pandoc.Space())
      p.content:insert(1, b.content[1])
      out:insert(p)
    elseif b.t == "Div" then
      flush()
      out:insert(pandoc.Div(blank(b.content), b.attr))
    elseif (b.t == "Para" or b.t == "Plain") and pandoc.utils.stringify(b):match("^%s*{{[%w_ -]+}}%s*$") then
      -- a placeholder the court's filter fills ({{SIGNATURE}}, {{contents}}) stays where it is
      flush()
      out:insert(b)
    elseif b.t == "HorizontalRule" then
      flush()
      out:insert(b)
    else
      pending[#pending + 1] = b
    end
    ::continue::
  end
  flush()
  return out
end

function Pandoc(doc)
  doc.blocks = blank(doc.blocks)
  return doc
end
