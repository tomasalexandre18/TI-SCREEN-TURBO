; Remplissage et lettres de la page d'accueil. En C, une page mettait 950 ms.
	assume	adl=1
	section	.text

; void remplir(uint16_t *d, int l, int h, uint16_t c) : l colonnes de h pixels
	public	_remplir
_remplir:
	push	ix
	ld	ix, 0
	add	ix, sp
	ld	hl, (ix + 12)
	add	hl, hl
	dec	hl
	dec	hl
	ld	(ix + 12), hl		; octets a recopier apres le premier pixel
	ld	hl, (ix + 6)
.colonne:
	push	hl
	ld	a, (ix + 15)
	ld	(hl), a
	inc	hl
	ld	a, (ix + 16)
	ld	(hl), a
	inc	hl
	ex	de, hl
	pop	hl
	push	hl
	ld	bc, (ix + 12)
	ld	a, b
	or	a, c
	jr	z, .seul
	ldir				; chaque pixel copie le precedent
.seul:
	pop	hl
	ld	de, 480
	add	hl, de
	ld	de, (ix + 9)
	dec	de
	ld	(ix + 9), de
	ld	a, d
	or	a, e
	jr	nz, .colonne
	pop	ix
	ret

; void glyphe(uint16_t *d, const uint8_t *o, uint8_t l, uint8_t q, const uint16_t *teintes)
; l colonnes de 4q pixels, 2 bits par pixel ; `teintes` commence a une adresse multiple de 256. 0 = fond deja peint.
	public	_glyphe
_glyphe:
	push	ix
	ld	ix, 0
	add	ix, sp
	ld	de, (ix + 6)
	ld	hl, (ix + 9)
	ld	bc, (ix + 18)
.colonne:
	push	de
	ld	a, (ix + 15)
	ld	iyl, a
.quatre:
	ld	a, (hl)
	or	a, a
	jr	z, .vide
	add	a, a
	call	.pixel
	ld	a, (hl)
	rrca
	call	.pixel
	ld	a, (hl)
	rrca
	rrca
	rrca
	call	.pixel
	ld	a, (hl)
	rlca
	rlca
	rlca
	call	.pixel
.suite:
	inc	hl
	dec	iyl
	jr	nz, .quatre
	ex	(sp), hl
	ld	de, 480
	add	hl, de
	ex	de, hl
	pop	hl
	dec	(ix + 12)
	jr	nz, .colonne
	pop	ix
	ret
.vide:
	repeat 8
	inc	de
	end repeat
	jr	.suite
.pixel:
	and	a, 6
	ld	c, a
	ld	a, (bc)
	ld	(de), a
	inc	de
	inc	c
	ld	a, (bc)
	ld	(de), a
	inc	de
	ret
