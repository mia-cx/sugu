We've got a shallow die now. Add `["peel", face, x, y, mask]`. For each
hit remove just the outermost layer on the specified face, including both
surfaces of that layer. Leave holes alone. Everything underneath is real
paper again, including any marks and foil it carries. Use the same
mask, coordinate and error rules as for punch. Recalculate visible foil
at every proof, even if an earlier proof counted it as waste.
