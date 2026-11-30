record R<T>(T t) {
    public boolean equals(T o) {
        return false;
    }
}

record S<T extends CharSequence>(T t) {
    public boolean equals(T o) {
        return false;
    }
}
