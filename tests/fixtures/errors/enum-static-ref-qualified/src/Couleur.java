enum Couleur {
    BLEU, BLANC, ROUGE;
    static int n = 3;
    Couleur() {
        Object a = BLEU.BLANC;
        Object b = Couleur.BLEU.BLANC;
        Object c = BLEU.n;
        int d = BLEU.ordinal();
        Object e = this.BLEU;
    }
    { Object f = BLEU.BLANC.ROUGE; }
}
