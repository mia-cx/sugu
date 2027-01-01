The bay hide withdrew its gull count. It's still in the hide total
and the bay is still listed as the best place to see gulls. Could you
fix our two bird survey reports? Here's what we should have got.

```json
{"cards":[["bay","gull",1,4],["bay","tern",1,2],["bay","gull",2,-1],["fen","gull",1,1]]}
```

```json
{"hides":[["bay",2,1],["fen",1,1]],"birds":[["gull",1,["fen"]],["tern",2,["bay"]]],"bad":[]}
```

And these are the right results for a tie and a late card.

```json
{"cards":[["oak","rook",2,3],["ash","rook",1,3],["elm","wren",1,0],["oak","rook",1,9]]}
```

```json
{"hides":[["ash",3,1],["elm",0,0],["oak",3,1]],"birds":[["rook",3,["ash","oak"]],["wren",0,["elm"]]],"bad":[]}
```

We send a JSON object with `cards`, a list of up to 200 survey cards
in the order they came in. Each is `[hide, bird, revision, count]`.
Both names have 1 to 16 lowercase English letters. Revisions run
from 1 to 100 and counts from −10 to 10,000, all whole numbers.

A count below −1 means the card is spoilt. Set it aside. For each
combination of hide and bird, use the highest remaining revision.
On a tie use the last of those cards in the input. If that card
says −1, the observer withdrew the count. Leave that combination
out of both reports. A zero is a genuine count and stays in.

Return a JSON object with three lists.

- `hides` has one row per hide with at least one surviving count.
  Give `[hide, total birds, number of species with a positive count]`.
- `birds` has one row per species with at least one surviving count.
  Give `[bird, highest count at any one hide, list of all hides tied
  for that count]`. Include the list even for a single winner.
- `bad` lists the positions of all spoilt cards in input order,
  numbered from 1.

Sort hide rows by hide name, bird rows by bird name and each list of
tied hides by name. Use alphabetical order, shorter prefixes first.
