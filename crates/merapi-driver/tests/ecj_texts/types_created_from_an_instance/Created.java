class Created {
    private class Own {}
    private class Generic<T> {}
    private class Kept { private Kept(int i) {} }
    private class Extended {}
    private class Unused {}
    Object field = this.new Own();
    Object generic(Created c) { return c.new Generic<String>(); }
    Object kept(Created c) { return Created.this.new Kept(1); }
    Object extended() { return new Created().new Extended() {}; }
}
