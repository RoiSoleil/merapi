package a;

class Use {
    static <T extends b.Base & Keyed> Number key(T t) {
        return t.key("");
    }

    public static void main(String[] args) {
        System.out.println("compiled");
    }
}
