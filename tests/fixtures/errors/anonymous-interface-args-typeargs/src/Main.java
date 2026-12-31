class Main {
    interface I {
    }

    Object a = new <Object> I(1) {
    };

    Object b = this.new <Object> I(1) {
    };
}
