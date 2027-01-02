# O que mudou há pouco na imagem de um pedido, quadrado a quadrado, como o ajudante o conta
# (`uac/src/view/answer/settle.rs`): o que mexe por baixo ou ao lado, longe do botão, não impede de carregar nele.
TILE = 64  # igual ao do ajudante


class Still:
    def __init__(self):
        self.columns, self.tiles, self.waiting = 0, [], []

    def arrived(self, before, new):
        """Chegou `new`; `before`: a anterior."""
        width, height = new.size
        self.columns = -(-width // TILE)
        count = self.columns * -(-height // TILE)
        if before is None or before.size != new.size or len(self.tiles) != count:
            self.tiles, self.waiting = [None] * count, [True] * count
            return
        line = width * 3
        for row in range(height):
            old, now = before.pixels[row * line:(row + 1) * line], new.pixels[row * line:(row + 1) * line]
            if old == now:
                continue
            for column in range(self.columns):
                part = slice(column * TILE * 3, (column + 1) * TILE * 3)
                if old[part] != now[part]:
                    self.waiting[row // TILE * self.columns + column] = True

    def forget(self):
        """Deixou de estar à vista, ou convém olhar outra vez: conta tudo como novo."""
        self.waiting = [True] * len(self.waiting)

    def seen(self, now):
        for tile, waiting in enumerate(self.waiting):
            if waiting:
                self.tiles[tile], self.waiting[tile] = now, False

    def since(self, point, now, wait):
        """Quieto há este tempo; com `point`, só ali, à volta e tudo o que fica por cima, onde estão o nome e o editor."""
        for tile, at in enumerate(self.tiles):
            if point:
                away = tile // self.columns - point[1] // TILE, tile % self.columns - point[0] // TILE
                if away[0] >= 0 and not (abs(away[0]) <= 1 and abs(away[1]) <= 1):
                    continue
            if self.waiting[tile] or at is None or now - at < wait:
                return False
        return True
