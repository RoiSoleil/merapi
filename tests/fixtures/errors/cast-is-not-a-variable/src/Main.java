class Main {
    void m(Object o) {
        int i = 0;
        (int) i -= 2;
        ((int) i)++;
        (int) i = 3;
        (Object) o = null;
        (int) nope /= 2;
        ((int) nope)++;
        (int) nope = 3;
        (Nope) i = 4;
        (long) (int) i = 5;
        ((int) i) += (int) i;
    }
}
