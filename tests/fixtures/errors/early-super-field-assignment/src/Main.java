class Main {
    int x;
    boolean b;

    class Inner extends Main {
        Inner() {
            int y = super.x;
            super.x = 1;
            super.x += 2;
            ++super.x;
            super.x++;
            int z = -super.x;
            super.b = true;
            super.x *= 3;
            super();
        }
    }
}
