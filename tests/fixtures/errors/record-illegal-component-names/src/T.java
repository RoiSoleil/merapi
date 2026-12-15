record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}

record U(String s, Object equals) {
    int use() {
        return hashCode() + toString().length() + equals.hashCode();
    }
}

record V(int cl\u006fne) {}
