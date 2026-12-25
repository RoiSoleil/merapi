class Main {
    static <S extends Readable & AutoCloseable> void m(S s) throws Exception {
        try (S x = s) {
            x.read(null);
        }
    }
}
