package foreachinter;

class Inter {
    interface I { boolean on(); }
    static <F extends Enum<F> & I> int m(F[] fs) {
        int n = 0;
        for (I f : fs) {
            if (f.on()) n++;
        }
        return n;
    }
}
