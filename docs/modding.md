# Making mods

This guide is for people who want to add something to the game and do not write programs. It makes one object, a flower tub that can be bought, from two pictures and one text file. The finished files are in [examples/mods/flower-tub](../examples/mods/flower-tub).

You need RustyZoo, the game, a paint program that saves PNG pictures with transparency, and a text editor.

## What a mod is

A mod is a folder, or a `.zip` or `.ztd` file (a `.ztd` is a ZIP file with another ending). It holds files under the names the game looks for. A new name adds something. A name that the game has already replaces that file. Your game folder is never changed.

Mods go in the folder `Mods`, next to `Saved Games`:

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\RustyZoo\Mods` |
| macOS | `~/Library/Application Support/RustyZoo/Mods` |
| Linux | `~/.local/share/RustyZoo/Mods` |
| Linux, Flatpak | `~/.var/app/com.rustyzoo.game/data/RustyZoo/Mods` |

The launcher opens it for you: press **Mods**, then **Open the folder**. The same page turns each mod on or off and changes the order. When two mods hold the same file, the one higher in the list wins. A change counts from the next start of the game. [usage.md](usage.md#mods) has the details.

## Typing a command

Some steps of this guide use a command of RustyZoo. Open a terminal in the folder of your mod: on Windows, right-click in the folder and choose "Open in Terminal". The commands below begin with `rustyzoo`. If the terminal does not know that word, write the full path of the program in its place:

- Windows: the path of `rustyzoo.exe`, for example `& "C:\Games\RustyZoo\rustyzoo.exe"` (the `&` is needed in PowerShell)
- macOS: `/Applications/RustyZoo.app/Contents/MacOS/rustyzoo`
- Linux: the path of the program or of the AppImage; for the Flatpak, `flatpak run com.rustyzoo.game`

## Your first object

### 1. Choose a name

Choose one short word for the object, in small letters and digits. Begin it with letters of your own, so that no other mod uses the same word. The sample uses `rzflowertub`.

Saved zoos remember the object by this word. Once you have shared the mod, never change it.

### 2. Make the folders

In `Mods`, make a folder for the mod with these folders in it:

```
flower-tub/
  pictures/
    idle/       the picture on the map
    icon/       the picture in the buy panel
  scenery/      the text file that describes the object
```

To follow with the sample, copy `examples/mods/flower-tub` into `Mods`: it has the two pictures and the text file, and you can go on with step 4.

### 3. Draw the pictures

Save both pictures as `all.png`, one in `pictures/idle` and one in `pictures/icon`.

On the map, the view looks down from the side. A tile of the ground is a diamond 64 pixels wide and 32 high, and a quarter of a tile is 32 wide and 16 high. The sample is 40 x 64 pixels and its tub fits on a quarter of a tile. Leave the background transparent. A pixel is either there or not: soft edges and half-transparent shadows become hard.

Draw the icon 45 x 32 pixels, with a background. A larger picture covers the buttons beside it.

Each picture may have at most 255 colours. If it has more, `make-ani` says how many: use the "indexed colours" or "reduce colours" command of your paint program.

One picture is enough when the object looks the same from every side. For a bench or a statue, draw the four sides as `dir1-NE.png`, `dir3-SE.png`, `dir5-SW.png` and `dir7-NW.png` instead of `all.png`. Something that moves has more pictures. [usage.md](usage.md) tells how they are named, under `make-ani`.

### 4. Turn the pictures into game files

In the folder of the mod, type:

```
rustyzoo make-ani pictures/idle . --name objects/rzflowertub/idle --anchor "20,56"
rustyzoo make-ani pictures/icon . --name objects/rzflowertub/icon
```

For an object of your own, write its word in place of `rzflowertub`. The dot means "here". Each line makes a folder with the name you give: `objects/rzflowertub/idle` and `objects/rzflowertub/icon`.

`--anchor` is the point of the picture that stands on the middle of its ground, counted in pixels from the left and from the top. For the tub it is the middle of its bottom: 20 from the left, 56 from the top. If your object floats or sits beside its place, change these two numbers. The icon needs no anchor.

To change a picture later, delete the folder that `make-ani` made for it and type the line again. Do not rename that folder: its name is also written inside the files.

### 5. Describe the object

Copy [rzflowertub.ucs](../examples/mods/flower-tub/scenery/rzflowertub.ucs) into your `scenery` folder and give it the word of step 1 as its name. Open it with a text editor. A line that begins with `;` explains the line below it. Change:

- `cPurchaseCost`, the price;
- `cFootprintX` and `cFootprintY`, the ground it takes, counted in half tiles: 1 and 1 is a quarter of a tile, 2 and 2 is a whole tile;
- the word under `[Member]`, the tab that sells it: `scenery`, `foliage` or `rocks`;
- the names of the pictures under `[Animations]` and `[Icon]`. They are the names you gave to `make-ani` with the last word written twice: `objects/rzflowertub/idle` becomes `objects/rzflowertub/idle/idle.ani`. The icon is written without `.ani`;
- the texts. `[1033]` is English and `[1036]` is French. The game takes its own language, and the one named under `[defaultLCID]` when yours has no texts in it. `cName` is the name in the buy panel. `cTheString` is the name inside a sentence, for example when an animal does not like the object. `cLongHelp` is a help text, which the game hardly ever shows for scenery.

Leave `cNameID = 19000`. It tells the game that the texts are in this file.

Two things go wrong often:

- Windows hides the end of file names, so that `rzflowertub.ucs` is really `rzflowertub.ucs.txt` and the game does not see it. Turn on "File name extensions" in the View menu of the Explorer.
- Letters with accents are right only when the file is saved as "ANSI" (Windows-1252). Saved as UTF-8, each one shows as two wrong characters.

### 6. Test it

Type:

```
rustyzoo check-mods
```

It lists your mods and says what is wrong or missing in them, and which files two mods share. For the sample it ends with "0 errors, 0 warnings". It does not see everything: when the object is not in the buy panel, look at the word under `[Member]`; when its button is empty, at the line under `[Icon]`; when it has no name, at `cNameID` and `cName`.

Then start the launcher, press **Mods** and see that the mod is there and on. A mark on its line means a problem: click it to read what to do. Press Play and open a zoo. The flower tub is in the buy panel for buildings and scenery, on the scenery tab. Place it, and turn the view all the way round to see that it stays on its place.

Over the main menu the game says that objects made by players are installed. This is normal: it says so for every object, animal or building of the kind described here. A box in the message turns it off.

## Sharing it

Open the folder of the mod, select `objects` and `scenery`, and make a ZIP file of them. `pictures` can stay out: the game does not read it. The name of the ZIP file is the name of the mod in the launcher.

On a Mac, make the ZIP file with a command, because the one of the Finder can hold hidden files that the game takes for objects:

```
zip -r flower-tub.zip objects scenery
```

The person who gets it presses **Mods**, then **Add a mod**. In a ZIP file that is copied into `Mods` by hand, `objects` and `scenery` must be at the top, not inside another folder.

Share only what you made yourself. Never put a file of the game in it, changed or not.

The files are those of the 2001 game. The flower tub works there too: we put the ZIP file in the folder `dlupdate` of the Complete Collection, and the tub was for sale and stood on the same pixels as in RustyZoo.

## What a saved zoo keeps

A saved zoo does not hold your object, only its word and where it stands. So:

- Changing the pictures, the texts or the price is safe.
- Renaming the `.ucs` file is not. The tubs of older zoos are missing, as if the mod was gone.
- Without the mod, a zoo opens without the tubs, and a message counts them. The Enhanced version keeps them in the save and puts them back when the mod is back. The Original version loses them at the next save, as the 2001 game does. RustyZoo keeps a copy of the old zoo before that save. [More about it](usage.md#a-zoo-opened-without-its-mods).

## Changing one value of a file

A patch changes some lines of a file of the game and leaves the rest as it is. It works in the Enhanced version only: the Original version and the 2001 game ignore it.

A patch has the path and name of the file it changes, with `.patch` at the end. To change the price of the lion, make a mod with the text file `animals/lion.ai.patch`:

```
[f/Characteristics/Integers]
cPurchaseCost = 500
```

To find what to write, print the file with `rustyzoo cat animals/lion.ai`. Look for the line to change, then go up to the first line in square brackets: that is its section. Copy both exactly, with the same capital letters. Some things are lists, with the same word on several lines of a section. The patch replaces the whole list, so write all its lines, also the ones that stay the same.

A mistake in the section or the word changes nothing in the game, and no command tells you. `check-mods` only sees a wrong file name. So check it yourself, in the folder of the mod:

```
rustyzoo --mods .. which animals/lion.ai
rustyzoo --mods .. cat animals/lion.ai
```

The two dots mean the folder above, `Mods`, with all the mods in it. `which` must name your file after "patched by", and `cat` must print the new value.

Two mods can change the same file. When both change the same line, the one higher in the list wins.

A patch holds only your own lines, so you can share it: put the folder `animals` in the ZIP file.

Give a new object files of its own, as in this guide. Do not add it through a patch of a list of the game: a zoo opened without the mod could then not say which mod is missing.

## Replacing a file of the game

A file in your mod with the same path and name as one of the game is used in its place. Three commands help to find it, here for the lion:

```
rustyzoo ls "animals/lion*"
rustyzoo which animals/lion.ai
rustyzoo cat animals/lion.ai
```

`ls` lists names, `which` says where a file comes from, and `cat` prints it. To take a file out, copy the archive that `which` names to another folder, change its ending from `.ztd` to `.zip` and open it. For new pictures, give `make-ani` the name that the game uses. The whole file is replaced: if two mods change the same file, only the first one in the list counts. To change a few values, a patch is better.

A changed copy of a definition file is still mostly the work of the people who made the game. Keep it for yourself. A patch can be shared.

## Animals and buildings

They work like the tub, with another ending:

| Ending | Makes |
| --- | --- |
| `.ucs` | scenery |
| `.ucb` | a building |
| `.uca` | an animal: a male, a female and a young one |

A building is sold on the `structures` tab. Its file also says who can use it, how many at once, what it sells and what that costs. Look at a small one of the game first: `rustyzoo cat scenery/building/vendfood.ai`.

An animal is much more work. It needs pictures from five sides for each thing it does, for the male, the female and the young one, and its file says what it eats, where it likes to live and how it behaves. `[AnimPath]` names the folder of the pictures of each of the three. Begin with a file of the game, such as `animals/lion.ai`, and change one thing at a time.

Fences cannot be made this way.

## The other way: a list file

The files of the game are not found by their ending. A list names them, and your mod can bring its own list. You need one for things that have no ending of their own, such as paths and fences.

A list is a text file at the top of the mod, not in a folder. Its name begins with the kind of thing and ends in `.cfg`: `scener`, `bldg`, `animal`, `fences`, `paths`. Add something of your own to the name, as in `scenery-rz.cfg`, because a list with the name of another one hides it. For the tub, with its file named `rzflowertub.ai`, it is:

```
[objects]
other

[other]
rzflowertub = scenery/rzflowertub.ai
```

With `cNameID = 19000` the texts can stay in the file, as before. Fences are the exception: all fences made by players share one name. A fence needs a number of its own and a language library (`lang*.dll`) that holds its texts. RustyZoo reads such a library in the folder of a mod but does not make one, and it cannot be inside a ZIP file.

## Limits

- The path of a picture may have at most 63 characters, `.ani` included. The 2001 game crashes on a longer one, and `make-ani` refuses it.
- One set of pictures may have at most 255 colours together.
- Keep each text under 500 characters: the 2001 game has no room for more.
