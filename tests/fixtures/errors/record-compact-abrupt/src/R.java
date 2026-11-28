public record R(String s) {
    R {
        if (s.isEmpty()) {
            throw new IllegalArgumentException();
        }
        throw new IllegalStateException();
        System.out.println(s);
    }
}
