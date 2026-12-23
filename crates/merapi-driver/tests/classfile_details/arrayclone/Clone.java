package arrayclone;

class Clone {
    static Object m(Object o) {
        Object r = ((Object[]) o).clone();
        Object s;
        s = ((String[]) o).clone();
        String[] t = ((String[]) o).clone();
        return ((int[]) o).clone();
    }
}
